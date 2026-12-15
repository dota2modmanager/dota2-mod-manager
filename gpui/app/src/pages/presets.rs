//! Presets (renderer/presets/, styles/presets.css): what is on now saved under a name, and put
//! back with one press. A card leads with the mods' pictures and a line of counts by category,
//! as PresetCard.tsx does; a received preset waits to be installed. Renaming, updating and the
//! ways to send one to somebody else are views/presets.ts's.

use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, FontWeight, SharedString, Window};
use serde_json::{json, Value};

use super::widgets::{btn, view_title, Btn, Size};
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::i18n::plural;
use crate::icons::icon;
use crate::motion::{CardIn, Enters};
use crate::theme::*;
use crate::words::{cat_icon, cat_name, cosmetic_meta};
use crate::{L, Shell};

/// Pictures on a card before the rest is a count (views/presets.ts STRIP).
const STRIP: usize = 12;

/// ui/format.ts fmtMB: the size of a saved file, one decimal.
fn fmt_mb(bytes: f64) -> String {
    format!("{:.1}", bytes / 1024. / 1024.)
}

/// views/presets.ts mods(n): a count in the window's own plural.
fn mods(n: usize) -> String {
    format!("{n} {}", plural(n as i64, "мод", "мода", "модов"))
}

impl Shell {
    pub fn load_presets(&mut self, cx: &mut Context<Self>) {
        self.call("presets:list", vec![], cx, |this, r, _| {
            if let Ok(Value::Array(list)) = r {
                this.presets = list;
            }
        });
    }

    /// views/presets.ts save: an empty name is a word, not a call; the field clears on success.
    fn save_preset(&mut self, cx: &mut Context<Self>) {
        let name = self.preset_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.toast(L!("Введи название пресета"), ToastKind::Info, cx);
            return;
        }
        self.call("presets:save", vec![json!(name.clone())], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {
                this.preset_input.update(cx, |i, cx| i.set_text("", cx));
                this.toast(L!("Пресет «{0}» сохранён", name), ToastKind::Ok, cx);
                this.load_presets(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/presets.ts apply and resolve: the same words for what went on, and a channel that
    /// rejects must not leave the button lying about it.
    fn preset_action(&mut self, channel: &'static str, id: String, cx: &mut Context<Self>) {
        // tableLooks: a look outside the heroes' own slots is a line in the game's item table
        let waits = channel == "presets:apply"
            && !self.settings.schema_patch
            && self.presets.iter().find(|p| p["id"] == id.as_str()).is_some_and(|p| {
                p["picks"].as_array().into_iter().flatten().any(|x| !x["slot"].as_str().unwrap_or("").starts_with("item:"))
            });
        self.busy_preset = Some(id.clone());
        self.call(channel, vec![json!(id)], cx, move |this, r, cx| {
            this.busy_preset = None;
            match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(v) => {
                    let n = v["installed"].as_u64().unwrap_or(0);
                    let text = if channel == "presets:resolve" {
                        L!("Установлено и применено: {0} {1}", n, plural(n as i64, "мод", "мода", "модов"))
                    } else if n > 0 {
                        L!("Пресет применён · доустановлено {0} {1}", n, plural(n as i64, "мод", "мода", "модов"))
                    } else {
                        L!("Пресет применён")
                    };
                    this.toast(text, ToastKind::Ok, cx);
                    let missing: Vec<&str> = v["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    if !missing.is_empty() {
                        this.toast(L!("Своих модов нет на этом компьютере, из каталога их не вернуть: {0}", missing.join(", ")), ToastKind::Info, cx);
                    }
                    for e in v["errors"].as_array().into_iter().flatten().filter_map(Value::as_str).take(3) {
                        this.toast(e.to_string(), ToastKind::Info, cx);
                    }
                    if waits {
                        this.toast(L!("Виды из игры в этом пресете ждут разрешения на таблицу предметов"), ToastKind::Info, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// views/presets.ts remove: asked once, in a dialog, not by a second press of the same button.
    fn delete_preset(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let d = Dialog::confirm(L!("Удалить пресет «{0}»?", name), L!("Удалить"), true, move |this, cx| {
            this.call("presets:delete", vec![json!(id)], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(_) => this.load_presets(cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// views/presets.ts menu: promptDialog with the name it has now.
    fn rename_preset(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.prompt_input.clone();
        input.update(cx, |i, cx| i.set_text(&name, cx));
        let d = Dialog::prompt(L!("Новое название пресета"), input, L!("Переименовать"), move |this, name, cx| {
            this.call("presets:rename", vec![json!(id), json!(name)], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(_) => this.load_presets(cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// views/presets.ts menu: the preset takes in what is on now.
    fn update_preset(&mut self, id: String, cx: &mut Context<Self>) {
        self.call("presets:update", vec![json!(id)], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(v) => {
                let n = v["count"].as_u64().unwrap_or(0);
                this.toast(L!("Пресет обновлён: {0} {1}", n, plural(n as i64, "мод", "мода", "модов")), ToastKind::Ok, cx);
                this.load_presets(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/presets.ts share, the file way: the core asks where to put it (owner_presets.rs).
    fn export_preset(&mut self, id: String, cx: &mut Context<Self>) {
        self.call("presets:export", vec![json!(id)], cx, |this, r, cx| match r {
            Ok(v) if v["cancelled"] == true => {}
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(v) => this.toast(L!("Пресет сохранён · {0} МБ", fmt_mb(v["size"].as_f64().unwrap_or(0.))), ToastKind::Ok, cx),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/presets.ts importFile and handlePresetImport: a received one waits to be installed.
    fn import_preset(&mut self, cx: &mut Context<Self>) {
        self.call("presets:importDialog", vec![], cx, |this, r, cx| match r {
            Ok(v) if v["cancelled"] == true => {}
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(v) => {
                this.toast(L!("Пресет «{0}» добавлен — нажми «Установить»", v["preset"]["name"].as_str().unwrap_or("")), ToastKind::Ok, cx);
                this.load_presets(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/presets/share.ts: the address is copied, never shown; what the link cannot carry
    /// is said beside it (views/presets.ts linkTitle).
    fn share_link(&mut self, id: String, cx: &mut Context<Self>) {
        self.call("presets:shareLink", vec![json!(id)], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(v) => {
                if let Some(web) = v["web"].as_str() {
                    cx.write_to_clipboard(ClipboardItem::new_string(web.to_string()));
                    this.toast(L!("Скопировано"), ToastKind::Ok, cx);
                }
                let skipped = v["skipped"].as_array().map_or(0, Vec::len);
                if skipped > 0 {
                    this.toast(
                        L!("Ссылка донесёт {0} из каталога; свои моды ({1}) в неё не влезут — для них нужен файл", v["count"].as_u64().unwrap_or(0), skipped),
                        ToastKind::Info,
                        cx,
                    );
                }
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    pub fn presets_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let presets = self.presets.clone();
        let cards: Vec<AnyElement> = presets.iter().map(|p| self.preset_card(p, cx)).collect();
        div()
            .id("presets")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(view_title(L!("Пресеты")))
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(muted())
                            .child(L!("Пресет хранит моды и виды из игры. Применённый, он включает ровно их, а всё остальное выключает: ничего не удаляется.")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex_1()
                                    .max_w(px(340.))
                                    .h(px(32.))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .rounded_full()
                                    .bg(surface())
                                    .border_1()
                                    .border_color(border())
                                    .child(self.preset_input.clone()),
                            )
                            .child(
                                btn("savePresetBtn", Btn::Primary, Size::Md, Some("save"), L!("Сохранить текущее состояние"))
                                    .on_click(cx.listener(|this, _, _, cx| this.save_preset(cx))),
                            )
                            .child(
                                btn("importPresetBtn", Btn::Plain, Size::Md, Some("upload_file"), L!("Открыть .d2mm"))
                                    .on_click(cx.listener(|this, _, _, cx| this.import_preset(cx))),
                            ),
                    )
                    .when(cards.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_2()
                                .py(px(48.))
                                .text_color(muted())
                                .child(icon("bookmarks", 44.).text_color(faint()))
                                .child(
                                    div()
                                        .font_family(HEAD)
                                        .text_size(px(TEXT_MD))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(text())
                                        .child(L!("Пресетов пока нет")),
                                )
                                .child(
                                    div()
                                        .max_w(px(420.))
                                        .text_size(px(TEXT_SM))
                                        .text_center()
                                        .line_height(gpui::relative(1.5))
                                        .child(L!("Пресет запоминает, какие моды включены: применил — эти включились, остальные выключились. Готовым можно поделиться ссылкой или файлом, а полученный .d2mm достаточно перетащить сюда.")),
                                ),
                        )
                    })
                    .children(cards),
            )
    }

    fn preset_card(&mut self, p: &Value, cx: &mut Context<Self>) -> AnyElement {
        if p["wanted"].is_null() {
            self.own_preset_card(p, cx)
        } else {
            self.shared_preset_card(p, cx)
        }
    }

    /// `.preset-card`: the head PresetCard.tsx draws, the covers and the counts by category.
    fn own_preset_card(&mut self, p: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = p["id"].as_str().unwrap_or("").to_string();
        let name = p["name"].as_str().unwrap_or("").to_string();
        let on = p["on"].as_str();
        let busy = self.busy_preset.as_deref() == Some(id.as_str());
        let mod_ids: Vec<String> =
            p["modIds"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let absent: Vec<Value> = p["absent"].as_array().cloned().unwrap_or_default();
        let picks: Vec<Value> = p["picks"].as_array().cloned().unwrap_or_default();
        // the members as this library has them: their pictures and what they are
        let members: Vec<(Option<String>, String)> = mod_ids
            .iter()
            .filter_map(|mid| self.installed.iter().find(|m| &m.id == mid))
            .map(|m| (m.preview.clone(), m.category_id.clone()))
            .collect();
        // a build outliving its installations: absent members count too (views/presets.ts)
        let n = members.len() + absent.len();
        let done = on == Some("active") && absent.is_empty();
        let count = [
            (n > 0 || picks.is_empty()).then(|| mods(n)),
            (!picks.is_empty()).then(|| L!("виды из игры: {0}", picks.len())),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");

        // views/presets.ts ownCard: groups by category, the biggest first; a look goes under
        // the catalog's own name for its slot (core/categories.ts catName/catIcon)
        let mut kinds: Vec<String> = members.iter().map(|(_, c)| c.clone()).collect();
        for a in &absent {
            kinds.push(a["categoryId"].as_str().filter(|s| !s.is_empty()).unwrap_or("other").to_string());
        }
        for pick in &picks {
            let slot = pick["slot"].as_str().unwrap_or("");
            kinds.push(format!("cosmetic:{}", if slot.starts_with("item:") { "items" } else { slot }));
        }
        let mut groups: Vec<(String, usize)> = vec![];
        for k in kinds {
            match groups.iter_mut().find(|(g, _)| *g == k) {
                Some((_, n)) => *n += 1,
                None => groups.push((k, 1)),
            }
        }
        groups.sort_by(|a, b| b.1.cmp(&a.1));

        // `.preset-strip`: installed covers lead, then the looks' pictures, then the absent
        let tile = |pic: AnyElement| {
            div().w(px(62.)).h(px(39.)).flex_none().rounded(px(RADIUS_XS)).overflow_hidden().bg(bg_elev()).flex().items_center().justify_center().child(pic).into_any_element()
        };
        let mut tiles: Vec<AnyElement> = vec![];
        for (rel, cat) in &members {
            let pic = match rel.as_deref() {
                Some(rel) => self.cover_in(Some(rel), RADIUS_XS, cx),
                None => icon(cat_icon(cat), 20.).text_color(faint()).into_any_element(),
            };
            tiles.push(tile(pic));
        }
        for pick in &picks {
            let slot = pick["slot"].as_str().unwrap_or("");
            let glyph = cosmetic_meta(if slot.starts_with("item:") { "items" } else { slot }).1;
            let pic = match self.item_icon(pick["name"].as_str().unwrap_or(""), cx) {
                Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(RADIUS_XS))),
                None => icon(glyph, 20.).text_color(faint()).into_any_element(),
            };
            tiles.push(tile(pic));
        }
        for a in &absent {
            let cat = a["categoryId"].as_str().filter(|s| !s.is_empty()).unwrap_or("other");
            tiles.push(
                div()
                    .w(px(62.))
                    .h(px(39.))
                    .flex_none()
                    .rounded(px(RADIUS_XS))
                    .border_1()
                    .border_dashed()
                    .border_color(border_strong())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(cat_icon(cat), 20.).text_color(faint()))
                    .into_any_element(),
            );
        }
        let rest = tiles.len().saturating_sub(STRIP);
        tiles.truncate(STRIP);

        let chips: Vec<AnyElement> = groups
            .into_iter()
            .map(|(kind, n)| {
                let (label, ic) = match kind.strip_prefix("cosmetic:") {
                    Some(slot) => cosmetic_meta(slot),
                    None => (cat_name(&kind, self.catalog.category(&kind).map(|c| c.label.as_str())), cat_icon(&kind)),
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded_full()
                    .bg(bg_elev())
                    .border_1()
                    .border_color(border())
                    .text_size(px(11.5))
                    .text_color(muted())
                    .child(icon(ic, 13.).text_color(primary()))
                    .child(label)
                    .child(div().font_weight(FontWeight::BOLD).text_color(text()).child(n.to_string()))
                    .into_any_element()
            })
            .collect();

        let badge = match on {
            Some("active") => Some((L!("Выбран"), "check_circle", primary(), primary_dim())),
            Some("changed") => Some((L!("Изменён"), "edit", muted(), bg_elev())),
            _ => None,
        };
        let apply_label = if done {
            L!("Применён")
        } else if on == Some("changed") {
            L!("Вернуть")
        } else {
            L!("Применить")
        };
        let apply_id = id.clone();
        let apply = btn(SharedString::from(format!("apply-{id}")), if done { Btn::Plain } else { Btn::Primary }, Size::Sm, None, apply_label)
            .when(busy || done, |d| d.opacity(0.45))
            .when(!busy && !done, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.preset_action("presets:apply", apply_id.clone(), cx)))
            });

        // the rest of what a preset can do, icon buttons as item_looks_pane.rs draws them
        let small = |glyph: &'static str, what: &str| {
            div()
                .id(SharedString::from(format!("{what}-{id}")))
                .size(px(30.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_color(muted())
                .cursor_pointer()
                .hover(|s| s.bg(surface_hover()).text_color(text()))
                .child(icon(glyph, 16.))
        };
        let upd_id = id.clone();
        let update = small("save", "pupd").on_click(cx.listener(move |this, _, _, cx| this.update_preset(upd_id.clone(), cx)));
        let (ren_id, ren_name) = (id.clone(), name.clone());
        let rename = small("edit", "pren")
            .on_click(cx.listener(move |this, _, window, cx| this.rename_preset(ren_id.clone(), ren_name.clone(), window, cx)));
        let exp_id = id.clone();
        let export = small("download", "pexp").on_click(cx.listener(move |this, _, _, cx| this.export_preset(exp_id.clone(), cx)));
        let link_id = id.clone();
        let link = small("link", "plink").on_click(cx.listener(move |this, _, _, cx| this.share_link(link_id.clone(), cx)));
        let (del_id, del_name) = (id.clone(), name.clone());
        let delete = small("delete", "pdel")
            .text_color(danger())
            .on_click(cx.listener(move |this, _, window, cx| this.delete_preset(del_id.clone(), del_name.clone(), window, cx)));

        div()
            .enters(CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .flex()
            .flex_col()
            .py(px(14.))
            .px(px(16.))
            .rounded(px(RADIUS_SM))
            .bg(surface())
            .border_1()
            .border_color(if on == Some("active") { primary() } else if on == Some("changed") { border_strong() } else { border() })
            .when(on == Some("changed"), |d| d.border_dashed())
            .when(on == Some("active"), |d| {
                d.shadow(vec![gpui::BoxShadow { color: primary().into(), offset: gpui::point(px(3.), px(0.)), blur_radius: px(0.), spread_radius: px(0.), inset: true }])
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().truncate().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(name))
                    .when_some(badge, |d, (label, ic, color, bg)| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(bg)
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color)
                                .child(icon(ic, 15.))
                                .child(label),
                        )
                    })
                    .child(div().text_size(px(13.)).text_color(muted()).child(count))
                    .when(!absent.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .rounded_full()
                                .border_1()
                                .border_color(alpha(warning(), 0.32))
                                .text_size(px(13.))
                                .text_color(warning())
                                .child(L!("{0} не установлено", absent.len())),
                        )
                    })
                    .child(apply)
                    .child(update)
                    .child(rename)
                    .child(export)
                    .child(link)
                    .child(delete),
            )
            .when(n == 0 && picks.is_empty(), |d| {
                d.child(div().mt(px(8.)).text_size(px(12.5)).text_color(muted()).child(L!("пусто (всё будет выключено)")))
            })
            .when(!tiles.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(12.))
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(tiles)
                        .when(rest > 0, |d| {
                            d.child(
                                div()
                                    .w(px(62.))
                                    .h(px(39.))
                                    .flex_none()
                                    .rounded(px(RADIUS_XS))
                                    .border_1()
                                    .border_dashed()
                                    .border_color(border_strong())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted())
                                    .child(format!("+{rest}")),
                            )
                        }),
                )
            })
            .when(!chips.is_empty(), |d| d.child(div().mt(px(10.)).flex().flex_wrap().gap(px(6.)).children(chips)))
            .into_any_element()
    }

    /// `.preset-card.shared` (PresetCard.tsx SharedPresetCard): what installing it would cost,
    /// before anything downloads.
    fn shared_preset_card(&mut self, p: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = p["id"].as_str().unwrap_or("").to_string();
        let name = p["name"].as_str().unwrap_or("").to_string();
        let busy = self.busy_preset.as_deref() == Some(id.as_str());
        let s = &p["status"];
        let num = |k: &str| s[k].as_u64().unwrap_or(0);
        let (installed, download, embedded, free) = (num("installed"), num("download"), num("embedded"), num("free"));
        let unavailable: Vec<&str> = s["unavailable"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let total = installed + download + embedded + free + unavailable.len() as u64;
        let mut bits: Vec<String> = vec![];
        if installed > 0 {
            bits.push(L!("{0} уже стоят", installed));
        }
        if download > 0 {
            bits.push(L!("{0} скачать из каталога", download));
        }
        if embedded > 0 {
            bits.push(L!("{0} внутри файла", embedded));
        }
        if free > 0 {
            bits.push(L!("виды из игры: {0}", free));
        }
        let mods_line = if bits.is_empty() { L!("нечего устанавливать") } else { bits.join(" · ") };
        let author = p["source"]["author"].as_str().unwrap_or("");
        let tag = if author.is_empty() { L!("получен") } else { format!("{} · {author}", L!("получен")) };
        let note = p["source"]["note"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
        let warn = (!unavailable.is_empty()).then(|| {
            let shown = unavailable.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            let more = if unavailable.len() > 5 { "…" } else { "" };
            format!("{} {shown}{more}", L!("Не найдены ни у тебя, ни в файле:"))
        });

        let resolve_id = id.clone();
        let install = btn(SharedString::from(format!("apply-{id}")), Btn::Primary, Size::Sm, Some("download"), L!("Установить"))
            .when(busy, |d| d.opacity(0.45))
            .when(!busy, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.preset_action("presets:resolve", resolve_id.clone(), cx)))
            });
        let (del_id, del_name) = (id.clone(), name.clone());
        let delete = btn(SharedString::from(format!("pdel-{id}")), Btn::Danger, Size::Sm, None, L!("Удалить"))
            .on_click(cx.listener(move |this, _, window, cx| this.delete_preset(del_id.clone(), del_name.clone(), window, cx)));

        div()
            .enters(CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .flex()
            .flex_col()
            .gap(px(8.))
            .py(px(14.))
            .px(px(16.))
            .rounded(px(RADIUS_SM))
            .bg(primary_dim())
            .border_1()
            .border_color(primary())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().truncate().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(name))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(2.))
                            .rounded_full()
                            .bg(surface())
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(primary())
                            .child(tag),
                    )
                    .child(div().text_size(px(13.)).text_color(muted()).child(mods(total as usize)))
                    .child(install)
                    .child(delete),
            )
            .when_some(note, |d, note| d.child(div().text_size(px(12.5)).text_color(text()).opacity(0.85).child(note)))
            .child(div().text_size(px(12.5)).text_color(muted()).child(mods_line))
            .when_some(warn, |d, w| {
                d.child(div().flex().items_center().gap(px(7.)).text_size(px(12.)).text_color(warning()).child(icon("warning", 16.)).child(w))
            })
            .into_any_element()
    }
}
