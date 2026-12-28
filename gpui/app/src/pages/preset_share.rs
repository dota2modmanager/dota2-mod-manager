//! Sharing a preset (views/presets/share.ts shareSheet and shareDialog, styles/presets.css .share-box).
//! One door with the ways behind it: publish to the community, a link that installs from the
//! catalog, and a file that carries anything. The file's pre-flight says what travels as a
//! reference and what as bytes, so a 190 MB file is a choice and not a surprise. The picture
//! of the link is drawn in preset_picture.rs. This file also holds PresetUi, the presets screen's whole state.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, Entity, FontWeight, Image, ImageFormat};
use serde_json::{json, Value};

use super::preset_community::{CommunityShare, CommunityState};
use super::preset_menu::PresetMenu;
use super::preset_picture::{self, Colours, PresetPicture};
use super::preset_table::TableAsk;
use super::widgets::{btn, check_box, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::i18n::plural;
use crate::icons::icon;
use crate::text_input::{Changed, TextInput};
use crate::theme::*;
use crate::{L, Shell};

/// ui/format.ts fmtMB: the size of a saved file, one decimal.
fn fmt_mb(bytes: f64) -> String {
    format!("{:.1}", bytes / 1024. / 1024.)
}

/// One heavy mod of the file pre-flight: its key to leave it out, its name and size.
#[derive(Clone)]
pub struct PlanEntry {
    pub key: String,
    pub name: String,
    pub size: f64,
    pub keep: bool,
}

/// The share window open over the screen: the sheet of ways, or the file's pre-flight.
#[derive(Clone)]
pub struct Share {
    pub id: String,
    pub name: String,
    /// true for the sheet of ways, false for the file pre-flight
    pub sheet: bool,
    pub link: Value,
    pub community: CommunityShare,
    pub published_id: Option<String>,
    pub heavy: Vec<PlanEntry>,
    pub refs: usize,
    pub gone: usize,
}

/// The presets screen's state, one field in Shell (presets.rs and the preset_* files).
#[derive(Default)]
pub struct PresetUi {
    /// PresetInside.tsx: which cards are open, and which show all their heroes
    pub inside_open: HashSet<String>,
    pub inside_all_heroes: HashSet<String>,
    /// built once per open card while data is unchanged, so scrolling never re-sorts or scans
    pub inside_cache: HashMap<String, Arc<super::preset_inside::InsideModel>>,
    /// own/shared presets cache, keyed by (own_rev, lib_gen, cat_count, mod_count, lang)
    pub own_rev: u64,
    pub own_cache_key: (u64, u64, usize, usize, u8),
    pub own_cache: Vec<Arc<super::presets::CachedPreset>>,
    /// virtualised list state for the whole presets page (presets.rs)
    pub list: Option<super::presets::PresetListState>,
    /// the card's right-button menu (preset_menu.rs)
    pub menu: Option<PresetMenu>,
    /// the share window (this file)
    pub share: Option<Share>,
    pub share_author: Option<Entity<TextInput>>,
    pub share_note: Option<Entity<TextInput>>,
    pub share_about: Option<Entity<TextInput>>,
    /// the community section (preset_community.rs)
    pub community: CommunityState,
    pub community_input: Option<Entity<TextInput>>,
    /// the item table question (preset_table.rs)
    pub table_ask: Option<TableAsk>,
    /// how a weather is to go on (weather_ask.rs)
    pub weather_ask: Option<super::weather_ask::WeatherAsk>,
}

impl PresetUi {
    /// The text fields and the Escape that closes what is on top, made once at start.
    pub fn init(&mut self, cx: &mut Context<Shell>) {
        let author = cx.new(|cx| TextInput::new(L!("Твой ник (необязательно)"), cx));
        let note = cx.new(|cx| TextInput::new(L!("Пара слов о сборке (необязательно)"), cx));
        let about = cx.new(|cx| TextInput::new(L!("Пара слов о пресете (необязательно)"), cx));
        let search = cx.new(|cx| TextInput::new(L!("Поиск по названию, автору или моду…"), cx));
        cx.subscribe(&search, |this, input, _: &Changed, cx| {
            this.preset_ui.community.query = input.read(cx).text().trim().to_string();
            this.preset_ui.community.shown = super::preset_community::PAGE;
            cx.notify();
        })
        .detach();
        self.share_author = Some(author);
        self.share_note = Some(note);
        self.share_about = Some(about);
        self.community_input = Some(search);
        // ui/dialog.ts: Escape closes the share window, the table question and the card menu
        cx.observe_keystrokes(|this, e, _, cx| {
            if e.keystroke.key.as_str() == "escape" {
                this.preset_escape(cx);
            }
        })
        .detach();
    }
}

impl Shell {
    /// Escape closes the topmost of the presets screen's own layers; true when it handled one.
    pub fn preset_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.report_close(cx) {
            return true;
        }
        if self.preset_ui.share.is_some() {
            self.preset_ui.share = None;
            cx.notify();
            return true;
        }
        if self.preset_ui.weather_ask.is_some() {
            self.close_weather_ask(cx);
            return true;
        }
        if self.preset_ui.table_ask.is_some() {
            self.answer_table(false, cx);
            return true;
        }
        if self.preset_ui.menu.is_some() {
            self.preset_ui.menu = None;
            cx.notify();
            return true;
        }
        false
    }

    /// views/presets.ts share: the link is made up front, then the sheet of ways opens.
    pub fn open_share(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(p) = self.presets.iter().find(|p| p["id"].as_str() == Some(id.as_str())).cloned() else { return };
        let name = p["name"].as_str().unwrap_or("").to_string();
        let community = self.community_share(&p);
        let published_id = p["source"]["published"].as_str().map(str::to_string);
        if let Some(a) = &self.preset_ui.share_about {
            a.update(cx, |i, cx| i.set_text("", cx));
        }
        self.call("presets:shareLink", vec![json!(id)], cx, move |this, r, cx| {
            // a link that cannot be made (only own mods) leaves the sheet without a web address
            let link = r.unwrap_or(Value::Null);
            this.preset_ui.share = Some(Share { id, name, sheet: true, link, community, published_id, heavy: vec![], refs: 0, gone: 0 });
            cx.notify();
        });
    }

    /// shareSheet's copy: the address is hundreds of characters of code, copied never shown.
    fn copy_share_link(&mut self, cx: &mut Context<Self>) {
        let web = self.preset_ui.share.as_ref().and_then(|s| s.link["web"].as_str().map(str::to_string));
        if let Some(web) = web {
            cx.write_to_clipboard(ClipboardItem::new_string(web));
            self.toast(L!("Скопировано"), ToastKind::Ok, cx);
        }
    }

    /// The link as a picture on the clipboard (preset_picture.rs): the covers and a code for a phone.
    fn copy_share_picture(&mut self, cx: &mut Context<Self>) {
        let Some(share) = self.preset_ui.share.as_ref() else { return };
        let Some(link) = share.link["web"].as_str().map(str::to_string) else { return };
        let count = share.link["count"].as_u64().unwrap_or(0);
        let covers = super::presets::covers_of(&self.preset_ui.own_cache, &share.id);
        let store = self.previews.store.clone();
        let mut picture = PresetPicture {
            name: share.name.clone(),
            count: format!("{count} {}", plural(count as i64, "мод", "мода", "модов")),
            hint: L!("Наведи камеру телефона"),
            covers: vec![],
            link,
            colours: Colours { back: bg_base(), surface: surface_solid(), text: text(), muted: muted(), primary: primary() },
        };
        cx.spawn(async move |this, cx| {
            let png = cx
                .background_executor()
                .spawn(async move {
                    picture.covers = covers.iter().take(preset_picture::COVERS).filter_map(|rel| crate::previews::fetch(&store, rel)).collect();
                    preset_picture::draw(&picture)
                })
                .await;
            let _ = this.update(cx, |this, cx| match png {
                Some(png) => {
                    cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, png)));
                    this.toast(L!("Скопировано"), ToastKind::Ok, cx);
                }
                None => this.toast(L!("Не получилось скопировать картинку"), ToastKind::Error, cx),
            });
        })
        .detach();
    }

    /// shareSheet's file way: the plan of what travels, then the pre-flight window.
    fn share_file(&mut self, id: String, cx: &mut Context<Self>) {
        self.preset_ui.share = None;
        cx.notify();
        self.call("presets:exportPlan", vec![json!(id)], cx, move |this, r, cx| match r {
            Ok(v) => {
                let entries = v["entries"].as_array().cloned().unwrap_or_default();
                if entries.is_empty() {
                    this.toast(L!("В пресете нет модов"), ToastKind::Info, cx);
                    return;
                }
                let mut heavy: Vec<PlanEntry> = vec![];
                let (mut refs, mut gone) = (0usize, 0usize);
                let count = |e: &Value, heavy: &mut Vec<PlanEntry>, refs: &mut usize, gone: &mut usize| {
                    match e["kind"].as_str().unwrap_or("") {
                        "catalog" => *refs += 1,
                        "missing" => *gone += 1,
                        "embedded" => heavy.push(PlanEntry {
                            key: e["key"].as_str().unwrap_or("").to_string(),
                            name: e["name"].as_str().unwrap_or("").to_string(),
                            size: e["size"].as_f64().unwrap_or(0.),
                            keep: true,
                        }),
                        _ => {}
                    }
                };
                for e in &entries {
                    count(e, &mut heavy, &mut refs, &mut gone);
                    for m in e["members"].as_array().into_iter().flatten() {
                        count(m, &mut heavy, &mut refs, &mut gone);
                    }
                }
                let name = v["name"].as_str().unwrap_or("").to_string();
                let author = this.account.as_ref().and_then(|a| a.name.clone()).unwrap_or_default();
                if let Some(a) = &this.preset_ui.share_author {
                    a.update(cx, |i, cx| i.set_text(&author, cx));
                }
                if let Some(n) = &this.preset_ui.share_note {
                    n.update(cx, |i, cx| i.set_text("", cx));
                }
                this.preset_ui.share = Some(Share { id, name, sheet: false, link: Value::Null, community: CommunityShare::Off, published_id: None, heavy, refs, gone });
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// shareDialog's save: the file with what was left out, the author and the note.
    fn export_with_opts(&mut self, cx: &mut Context<Self>) {
        let Some(s) = &self.preset_ui.share else { return };
        let id = s.id.clone();
        let skip: Vec<String> = s.heavy.iter().filter(|e| !e.keep).map(|e| e.key.clone()).collect();
        let author = self.preset_ui.share_author.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        let note = self.preset_ui.share_note.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        self.preset_ui.share = None;
        cx.notify();
        self.call("presets:export", vec![json!(id), json!({ "skip": skip, "author": author, "note": note })], cx, |this, r, cx| match r {
            Ok(v) if v["cancelled"] == true => {}
            Ok(v) => this.toast(L!("Пресет сохранён · {0} МБ", fmt_mb(v["size"].as_f64().unwrap_or(0.))), ToastKind::Ok, cx),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// The share window over the screen: the sheet of ways, or the file's pre-flight.
    pub fn preset_share_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let share = self.preset_ui.share.as_ref()?.clone();
        let name = share.name.clone();
        let title = L!("Поделиться пресетом «{0}»", name);
        let body = if share.sheet { self.share_sheet_body(&share, cx) } else { self.share_plan_body(&share, cx) };
        let box_id = if share.sheet { "shareSheet" } else { "sharePlan" };
        Some(
            crate::toast_tray::covering()
                .id("shareOverlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| { this.preset_ui.share = None; cx.notify(); }))
                .child(
                    div()
                        .id(box_id)
                        .w(px(520.))
                        .max_h(px(760.))
                        .overflow_y_scroll()
                        .pt(px(24.))
                        .px(px(26.))
                        .pb(px(20.))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(win_edge())
                        .rounded(px(RADIUS_LG))
                        .shadow(win_light())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(div().font_family(HEAD).text_size(px(16.)).font_weight(FontWeight::BOLD).mb(px(14.)).child(title))
                        .child(body)
                        .child(
                            div().mt(px(16.)).flex().justify_end().gap(px(10.))
                                .child(btn("shareClose", Btn::Plain, Size::Md, None, if share.sheet { L!("Закрыть") } else { L!("Отмена") })
                                    .on_click(cx.listener(|this, _, _, cx| { this.preset_ui.share = None; cx.notify(); }))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// shareSheet: the community way, the link, and the file, the difference stated.
    fn share_sheet_body(&mut self, share: &Share, cx: &mut Context<Self>) -> AnyElement {
        let web = share.link["web"].as_str().map(str::to_string);
        let count = share.link["count"].as_u64().unwrap_or(0);
        let skipped: Vec<String> = share.link["skipped"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let community = share.community;
        let published_id = share.published_id.clone();
        let id = share.id.clone();

        let way_head = |ic: &'static str, label: String| {
            div().flex().items_center().gap(px(8.)).text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(text()).mb(px(8.))
                .child(icon(ic, 16.).text_color(primary())).child(label)
        };
        let hint = |t: String| div().mt(px(8.)).text_size(px(11.5)).text_color(muted()).line_height(gpui::relative(1.5)).child(t);

        // the community way, only when the service is on and there is a link to publish
        let community_way = (community != CommunityShare::Off && web.is_some()).then(|| {
            let inner = if community == CommunityShare::Published {
                let un_id = published_id.clone().unwrap_or_default();
                div().flex().flex_col()
                    .child(hint(L!("Пресет уже опубликован: его видят все в разделе «Пресеты сообщества».")))
                    .child(div().mt(px(8.)).child(
                        btn("shareUnpublish", Btn::Danger, Size::Md, Some("cloud_off"), L!("Снять с публикации"))
                            .on_click(cx.listener(move |this, _, window, cx| { this.preset_ui.share = None; cx.notify(); this.community_unpublish(un_id.clone(), false, window, cx); })),
                    ))
            } else {
                let pub_id = id.clone();
                let label = if community == CommunityShare::SignedOut { L!("Войти через Discord и опубликовать") } else { L!("Опубликовать") };
                div().flex().flex_col()
                    .child(self.share_input(self.preset_ui.share_about.clone()))
                    .child(div().mt(px(8.)).child(
                        btn("sharePublish", Btn::Primary, Size::Md, Some("publish"), label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let about = this.preset_ui.share_about.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
                                this.preset_ui.share = None;
                                cx.notify();
                                this.community_publish(pub_id.clone(), Some(about), window, cx);
                            })),
                    ))
                    .child(hint(L!("Все найдут его в «Пресетах сообщества» и поставят в одно нажатие.")))
            };
            div().py(px(12.)).flex().flex_col().child(way_head("public", L!("В приложении"))).child(inner)
        });

        // the link way
        let link_way = div().py(px(12.)).border_t_1().border_color(border()).flex().flex_col()
            .child(way_head("link", L!("Ссылка")))
            .when_some(web.clone(), |d, _| {
                let primary = community == CommunityShare::Off || community == CommunityShare::Published;
                d.child(btn("shareCopy", if primary { Btn::Primary } else { Btn::Plain }, Size::Md, Some("content_copy"), L!("Скопировать ссылку"))
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_share_link(cx))))
                .child(hint(L!("Открывается в менеджере и ставит моды из каталога: {0} {1}.", count, plural(count as i64, "мод", "мода", "модов"))))
                .when(!skipped.is_empty(), |d| {
                    let shown = skipped.iter().take(8).cloned().collect::<Vec<_>>().join(" · ");
                    let more = if skipped.len() > 8 { format!(" {}", L!("и ещё {0}", skipped.len() - 8)) } else { String::new() };
                    d.child(
                        div().mt(px(8.)).px(px(10.)).py(px(8.)).rounded(px(RADIUS_XS)).bg(alpha(warning(), 0.10)).border_1().border_color(alpha(warning(), 0.35))
                            .flex().flex_col().gap(px(4.)).text_size(px(12.5))
                            .child(div().flex().items_center().gap(px(4.)).text_color(warning()).child(icon("warning", 15.)).child(L!("Этих модов нет в каталоге, ссылка их не донесёт:")))
                            .child(div().text_color(muted()).line_height(gpui::relative(1.5)).child(format!("{shown}{more}")))
                            .child(div().text_size(px(11.5)).text_color(muted()).line_height(gpui::relative(1.5)).child(L!("Свой мод сначала отправь в каталог: «Мастерская» → «Кабинет автора». После модерации ссылка донесёт и его. Или сохрани пресет файлом."))),
                    )
                })
            })
            .when(web.as_deref().is_some_and(preset_picture::holds), |d| {
                d.child(div().mt(px(12.)).child(btn("sharePicture", Btn::Plain, Size::Md, Some("qr_code_2"), L!("Скопировать картинку"))
                    .on_click(cx.listener(|this, _, _, cx| this.copy_share_picture(cx)))))
                .child(hint(L!("Обложки модов и QR-код на ту же ссылку. Вставь в Discord или на стрим.")))
            })
            .when(web.is_none(), |d| d.child(hint(L!("В пресете только свои моды — ссылка их не донесёт."))));

        // the file way
        let file_id = id.clone();
        let file_way = div().py(px(12.)).border_t_1().border_color(border()).flex().flex_col()
            .child(way_head("description", L!("Файл")))
            .child(btn("shareFile", Btn::Plain, Size::Md, Some("save"), L!("Сохранить файлом…"))
                .on_click(cx.listener(move |this, _, _, cx| this.share_file(file_id.clone(), cx))))
            .child(hint(L!("Донесёт и те моды, которых нет в каталоге. Дальше выберешь, что положить внутрь.")));

        div().flex().flex_col().children(community_way).child(link_way).child(file_way).into_any_element()
    }

    /// shareDialog: what travels as a reference and what as bytes, with the boxes to leave one out.
    fn share_plan_body(&mut self, share: &Share, cx: &mut Context<Self>) -> AnyElement {
        let refs = share.refs;
        let gone = share.gone;
        let heavy = share.heavy.clone();
        let bytes: f64 = heavy.iter().filter(|e| e.keep).map(|e| e.size).sum();
        let size = if bytes > 512. * 1024. { format!("~{} {}", fmt_mb(bytes), L!("МБ")) } else { L!("несколько КБ") };

        let line = |ic: &'static str, bold: String, rest: String, hint_text: Option<String>, dim: bool| {
            let col = if dim { muted() } else { text() };
            div().flex().items_start().gap(px(10.)).mb(px(9.)).text_size(px(13.))
                .child(icon(ic, 19.).text_color(if dim { muted() } else { primary() }))
                .child(div().flex_1().text_color(col)
                    .child(div().flex().child(div().font_weight(FontWeight::BOLD).child(bold)).child(format!(" {rest}")))
                    .when_some(hint_text, |d, h| d.child(div().text_size(px(11.5)).text_color(muted()).child(h))))
        };

        let rows: Vec<AnyElement> = heavy.iter().enumerate().map(|(i, e)| {
            let keep = e.keep;
            div()
                .id(("shareItem", i))
                .flex().items_center().gap(px(9.)).px(px(7.)).py(px(5.)).rounded(px(RADIUS_XS)).cursor_pointer()
                .lit(surface_hover(), None)
                .child(check_box(keep, false))
                .child(div().flex_1().min_w_0().truncate().text_size(px(12.5)).child(e.name.clone()))
                .child(div().text_size(px(11.5)).text_color(muted()).child(format!("{} {}", fmt_mb(e.size), L!("МБ"))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = &mut this.preset_ui.share
                        && let Some(e) = s.heavy.get_mut(i)
                    {
                        e.keep = !e.keep;
                    }
                    cx.notify();
                }))
                .into_any_element()
        }).collect();

        div().flex().flex_col()
            .child(line("link", refs.to_string(), plural(refs as i64, "мод из каталога", "мода из каталога", "модов из каталога"), Some(L!("уедут ссылками, почти не весят")), false))
            .when(!heavy.is_empty(), |d| {
                d.child(line("inventory_2", heavy.len().to_string(), plural(heavy.len() as i64, "свой мод", "своих мода", "своих модов"), Some(L!("нет в каталоге, поедут файлом целиком")), false))
                .child(div().id("sharePlanList").max_h(px(220.)).overflow_y_scroll().flex().flex_col().children(rows))
            })
            .when(gone > 0, |d| d.child(line("block", gone.to_string(), plural(gone as i64, "мод не получится передать", "мода не получится передать", "модов не получится передать"), None, true)))
            .child(div().mt(px(8.)).child(self.share_input(self.preset_ui.share_author.clone())))
            .child(div().mt(px(8.)).child(self.share_input(self.preset_ui.share_note.clone())))
            .child(div().mt(px(14.)).flex().text_size(px(13.)).text_color(muted()).child(L!("Размер файла:")).child(div().font_weight(FontWeight::BOLD).text_color(text()).child(format!(" {size}"))))
            .child(div().mt(px(16.)).flex().justify_end().child(
                btn("shareSave", Btn::Primary, Size::Md, Some("save"), L!("Сохранить файл"))
                    .on_click(cx.listener(|this, _, _, cx| this.export_with_opts(cx))),
            ))
            .into_any_element()
    }

    /// presets.css .share-box .input: a line to type in, dressed as the window's fields.
    fn share_input(&self, input: Option<Entity<TextInput>>) -> gpui::Div {
        div()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(RADIUS_XS))
            .bg(bg_elev())
            .border_1()
            .border_color(border())
            .text_size(px(14.))
            .children(input)
    }
}
