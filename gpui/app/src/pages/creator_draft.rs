//! One draft as the catalog site's upload page walks it (renderer/creator/DraftWizard.tsx and
//! UpdatePanel.tsx): five steps, Files, Mod, Details, Credits and Review, with the card as the
//! catalog will draw it beside them, and the short panel of an update of a mod already in the
//! catalog. Fields are saved when a step is left (creator.rs creator_flush), as the original
//! saves them when a field loses focus; the readiness is the core's own (missing, problems).

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::{json, Value};

use super::creator::{field, input_box, is_sending, takes_video, Draft};
use super::creator_model::*;
use super::widgets::{btn, fchip, Btn, Choice, Size};
use crate::feel::Lit;
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

const HEX: [&str; 8] = ["#ddd4ff", "#ff8f8f", "#8fd3ff", "#ffffff", "#ffd36b", "#8fe3a0", "#d19bff", "#ff9fd0"];

/// DraftWizard.tsx STEPS: the labels of the stepper.
fn step_label(i: usize) -> String {
    [L!("Файлы"), L!("Мод"), L!("Детали"), L!("Авторы"), L!("Проверка")][i].clone()
}

fn step_text(i: usize) -> (String, String) {
    match i {
        0 => (L!("Файлы мода"), L!("VPK и картинка для каждого стиля. Стилей может быть до трёх: у каждого свой архив в одной карточке.")),
        1 => (L!("Что это за мод"), L!("Категория и название. Для мода героя название начинается с имени героя.")),
        2 => (L!("Детали"), L!("Описание и теги помогают понять, что входит в мод.")),
        3 => (L!("Кто сделал мод"), L!("Автор и, если нужно, соавтор, источник или кто доработал.")),
        _ => (L!("Проверка и отправка"), L!("Проверь всё ниже и отправь мод на модерацию или сохрани архив для ведущего.")),
    }
}

/// "#rrggbb" as a colour, or the theme's text colour for what does not read.
fn hex(s: &str) -> gpui::Rgba {
    u32::from_str_radix(s.trim_start_matches('#'), 16).ok().filter(|_| s.len() == 7).map(gpui::rgb).unwrap_or_else(text)
}

fn styles_json(d: &Draft) -> Vec<Value> {
    d.styles.iter().map(|s| json!({ "label": s.label, "colors": s.colors })).collect()
}

impl Shell {
    /// Which steps look filled in, for the stepper's dots.
    fn creator_filled(&self, d: &Draft) -> [bool; 5] {
        let slots = self.creator.opts.as_ref().and_then(|o| o.slot_tags.get(&d.category)).cloned().unwrap_or_default();
        [
            !d.styles.is_empty() && d.styles.iter().all(|s| s.vpk && s.picture),
            !d.name.trim().is_empty() && !d.category.is_empty() && (!is_hero_category(&d.category) || !d.hero.is_empty()),
            !d.category.is_empty() && (slots.is_empty() || slots.iter().any(|k| d.tags.get(k) == Some(&true))),
            d.author_mode == "skip" || !d.author.trim().is_empty(),
            d.ready(),
        ]
    }

    /// The card as the catalog will draw it, and the readiness under it.
    fn creator_side(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let cats = self.creator_categories();
        let cat = cats.iter().find(|c| c.0 == d.category).map(|c| c.1.clone()).unwrap_or_else(|| L!("Категория"));
        let who = if d.author_mode == "skip" || d.author.is_empty() { L!("Аноним") } else { d.author.clone() };
        let pic = match d.pictures.first().cloned().flatten() {
            Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(8.))),
            None => div().size_full().flex().items_center().justify_center().child(icon("image", 30.).text_color(faint())).into_any_element(),
        };
        let id = d.id.clone();
        div()
            .w(px(250.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(border())
                    .bg(surface())
                    .child(div().w_full().h(px(130.)).rounded(px(8.)).overflow_hidden().bg(surface_hover()).child(pic))
                    .child(div().font_weight(FontWeight::BOLD).truncate().child(if d.name.is_empty() { L!("Название мода") } else { d.name.clone() }))
                    .child(div().flex().justify_between().text_size(px(11.5)).text_color(muted()).child(cat).child(who)),
            )
            .child(self.creator_check(d))
            .child(
                btn("creatorDeleteBtn", Btn::Ghost, Size::Sm, Some("delete"), L!("Удалить черновик"))
                    .on_click(cx.listener(move |this, _, window, cx| this.creator_remove(id.clone(), window, cx))),
            )
            .into_any_element()
    }

    /// `.creator-check`: ready, or what is missing and what the catalog refuses.
    fn creator_check(&self, d: &Draft) -> AnyElement {
        let row = |ic: &'static str, t: String| div().flex().gap(px(8.)).items_start().text_size(px(12.5)).child(icon(ic, 16.).flex_none()).child(div().flex_1().min_w_0().child(t));
        let ready = d.ready();
        div()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(if ready { alpha(installed(), 0.4) } else { border() })
            .child(div().flex().items_center().gap(px(6.)).font_weight(FontWeight::BOLD).child(icon("checklist", 16.)).child(L!("Готовность")))
            .child(if ready {
                row("verified", L!("Готов к отправке")).text_color(installed())
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .when(!d.missing.is_empty(), |c| c.child(row("info", L!("Не хватает: {0}", d.missing.join(", ")))))
                    .when(!d.problems.is_empty(), |c| c.child(row("rule", L!("Для каталога нужно: {0}", d.problems.join(", ")))))
            })
            .into_any_element()
    }

    /// The send button with what blocks it, the progress of a send under way, and a failed one in full.
    fn creator_send_block(&mut self, d: &Draft, label: String, with_export: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.creator;
        let can = may_send(c.uploader, c.consent, d.missing.len(), d.problems.len(), c.sending.is_some(), c.busy);
        let this_sending = is_sending(c, &d.id);
        let why = blocked_reason(c.uploader, c.consent, d.missing.len(), d.problems.len()).map(|r| match r {
            "no_key" => L!("В этой сборке нет ключа загрузки в каталог"),
            "terms" => L!("Сначала прими условия загрузки"),
            _ => L!("Сначала прикрепи то, чего не хватает"),
        });
        let (sending, error) = (c.sending.clone(), c.send_error.clone().filter(|e| e.0 == d.id));
        let (busy, ready) = (c.busy, d.ready());
        let (up, ex) = (d.id.clone(), d.id.clone());
        let mut col = div().flex().flex_col().gap(px(10.)).child(
            div()
                .flex()
                .gap(px(10.))
                .child(
                    btn("creatorUploadBtn", Btn::Primary, Size::Md, Some("cloud_upload"), if this_sending { L!("Отправляю…") } else { label })
                        .when(!can, |b| b.opacity(0.45))
                        .when(can, |b| b.on_click(cx.listener(move |this, _, _, cx| this.creator_send(up.clone(), cx)))),
                )
                .when(with_export, |r| {
                    r.child(
                        btn("creatorExportBtn", Btn::Plain, Size::Md, Some("archive"), L!("Сохранить архив"))
                            .when(busy || !ready, |b| b.opacity(0.45))
                            .when(!busy && ready, |b| b.on_click(cx.listener(move |this, _, _, cx| this.creator_export(ex.clone(), cx)))),
                    )
                }),
        );
        if let Some(s) = sending.filter(|s| s.id == d.id) {
            col = col.child(self.creator_sending_note(&s));
        }
        if let Some((_, e)) = error {
            col = col.child(
                div().flex().gap(px(8.)).p(px(10.)).rounded(px(RADIUS_SM)).border_1().border_color(alpha(danger(), 0.5)).text_size(px(12.5)).text_color(danger())
                    .child(icon("error", 16.).flex_none())
                    .child(div().flex_1().min_w_0().child(L!("Не отправилось: {0}", e))),
            );
        }
        if let Some(w) = why {
            col = col.child(div().flex().items_center().gap(px(6.)).text_size(px(12.)).text_color(muted()).child(icon("info", 14.)).child(w));
        }
        col.into_any_element()
    }

    /// DraftWizard: the stepper, the step on screen, Back and Next, and the side card.
    pub fn creator_wizard(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let at = self.creator.step.min(4);
        let done = self.creator_filled(d);
        let mut stepper = div().flex().gap(px(6.)).mb(px(16.));
        for (i, &filled) in done.iter().enumerate() {
            let on = i == at;
            stepper = stepper.child(
                div()
                    .id(gpui::SharedString::from(format!("creatorStep-{i}")))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(6.))
                    .rounded_full()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if on { primary() } else { border() })
                    .bg(if on { primary_dim() } else { surface() })
                    .lit(surface_hover(), None)
                    .on_click(cx.listener(move |this, _, _, cx| this.creator_go(i, cx)))
                    .child(if filled && !on { icon("check", 14.).text_color(installed()).into_any_element() } else { div().text_size(px(12.)).font_weight(FontWeight::BOLD).child((i + 1).to_string()).into_any_element() })
                    .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(step_label(i))),
            );
        }
        let (title, desc) = step_text(at);
        let body = match at {
            0 => self.creator_files_step(d, cx),
            1 => self.creator_mod_step(d, cx),
            2 => self.creator_details_step(d, cx),
            3 => self.creator_credits_step(d, cx),
            _ => self.creator_review_step(d, cx),
        };
        let add_style = at == 0 && d.styles.len() < 3;
        let styles = styles_json(d);
        let head = div()
            .flex()
            .items_start()
            .justify_between()
            .mb(px(12.))
            .child(
                div()
                    .flex_1().min_w_0()
                    .child(div().font_family(HEAD).text_size(px(16.)).font_weight(FontWeight::BOLD).child(title))
                    .child(div().text_size(px(12.5)).text_color(muted()).child(desc)),
            )
            .when(add_style, |h| {
                h.child(btn("creatorAddStyle", Btn::Ghost, Size::Sm, Some("add"), L!("Ещё стиль")).on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = styles.clone();
                    s.push(json!({ "label": "" }));
                    this.creator_set(json!({ "styles": s }), cx);
                })))
            });
        let nav = div()
            .flex()
            .justify_between()
            .mt(px(16.))
            .child(if at > 0 {
                btn("creatorPrevBtn", Btn::Ghost, Size::Md, Some("arrow_back"), L!("Назад")).on_click(cx.listener(move |this, _, _, cx| this.creator_go(at - 1, cx))).into_any_element()
            } else {
                div().into_any_element()
            })
            .when(at < 4, |n| n.child(btn("creatorNextBtn", Btn::Primary, Size::Md, Some("arrow_forward"), L!("Далее")).on_click(cx.listener(move |this, _, _, cx| this.creator_go(at + 1, cx)))));
        let side = self.creator_side(d, cx);
        div()
            .flex()
            .gap(px(22.))
            .child(div().flex_1().min_w_0().flex().flex_col().child(stepper).child(head).child(body).child(nav))
            .child(side)
            .into_any_element()
    }

    /// Two colours of a style: a row of swatches to pick from.
    fn creator_swatches(&self, d: &Draft, style: usize, slot: usize, cx: &mut Context<Self>) -> AnyElement {
        let current = d.styles[style].colors.get(slot).cloned().unwrap_or_default();
        let mut row = div().flex().gap(px(5.));
        for (n, c) in HEX.iter().enumerate() {
            let (styles, chosen) = (styles_json(d), c.to_string());
            row = row.child(
                div()
                    .id(gpui::SharedString::from(format!("creatorColor-{style}-{slot}-{n}")))
                    .size(px(18.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(hex(c))
                    .border_2()
                    .border_color(if current.eq_ignore_ascii_case(c) { primary() } else { border() })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = styles.clone();
                        let mut colors: Vec<Value> = s[style]["colors"].as_array().cloned().unwrap_or_default();
                        while colors.len() <= slot {
                            colors.push(json!(chosen));
                        }
                        colors[slot] = json!(chosen);
                        s[style]["colors"] = json!(colors);
                        this.creator_set(json!({ "styles": s }), cx);
                    })),
            );
        }
        row.children(self.creator_hex_input(style, slot)).into_any_element()
    }

    fn creator_files_step(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let many = d.styles.len() > 1;
        let busy = self.creator.busy;
        let inputs = self.creator.inputs.clone();
        let mut col = div().flex().flex_col().gap(px(14.));
        for (i, s) in d.styles.iter().enumerate() {
            let drop = |id: String, ic: &'static str, title: String, sub: String, done: bool, picture: bool, img: Option<AnyElement>, cx: &mut Context<Self>| {
                let did = d.id.clone();
                div()
                    .id(gpui::SharedString::from(id))
                    .flex_1().min_w_0()
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_dashed()
                    .border_color(if done { alpha(installed(), 0.5) } else { border_strong() })
                    .when(busy, |b| b.opacity(0.5))
                    .when(!busy, |b| b.cursor_pointer().lit(surface_hover(), None).on_click(cx.listener(move |this, _, _, cx| this.creator_attach(did.clone(), i, picture, cx))))
                    .child(match img {
                        Some(i) => div().w_full().h(px(90.)).rounded(px(6.)).overflow_hidden().child(i).into_any_element(),
                        None => icon(ic, 26.).text_color(if done { installed() } else { primary() }).into_any_element(),
                    })
                    .child(div().font_weight(FontWeight::BOLD).text_size(px(13.)).child(title))
                    .child(div().text_size(px(11.5)).text_color(muted()).child(sub))
            };
            let pic_img = d.pictures.get(i).cloned().flatten().map(|im| crate::cover_of(Some(im), gpui::Corners::all(px(6.))));
            let mut block = div().flex().flex_col().gap(px(10.)).p(px(12.)).rounded(px(RADIUS_MD)).border_1().border_color(border());
            if many {
                let sid = d.id.clone();
                let two = s.colors.len() > 1;
                let styles = styles_json(d);
                let rm = styles.clone();
                let toggle = styles.clone();
                block = block.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().font_weight(FontWeight::BOLD).child(L!("Стиль {0}", i + 1)))
                        .children(inputs.as_ref().and_then(|inp| inp.labels.get(i)).map(|e| input_box(e).max_w(px(180.))))
                        .child(self.creator_swatches(d, i, 0, cx))
                        .when(two, |r| r.child(self.creator_swatches(d, i, 1, cx)))
                        .child(
                            btn(format!("creatorTwo-{i}"), Btn::Ghost, Size::Xs, Some(if two { "looks_one" } else { "looks_two" }), if two { L!("Один цвет") } else { L!("Два цвета") }).on_click(cx.listener(move |this, _, _, cx| {
                                let mut s = toggle.clone();
                                let first = s[i]["colors"][0].as_str().unwrap_or(HEX[0]).to_string();
                                s[i]["colors"] = if two { json!([first]) } else { json!([first, HEX[3]]) };
                                this.creator_set(json!({ "styles": s }), cx);
                            })),
                        )
                        .child(btn(format!("creatorRm-{i}"), Btn::Ghost, Size::Xs, Some("delete"), L!("Убрать стиль")).on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = rm.clone();
                            s.remove(i);
                            let _ = &sid;
                            this.creator_set(json!({ "styles": s }), cx);
                        }))),
                );
            }
            block = block.child(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(drop(
                        format!("creatorVpk-{i}"),
                        if s.vpk { "task" } else { "upload_file" },
                        if s.vpk { L!("VPK выбран") } else { L!("Выбрать VPK") },
                        if s.vpk { L!("Нажми, чтобы заменить") } else { L!("Файл .vpk собранного мода") },
                        s.vpk,
                        false,
                        None,
                        cx,
                    ))
                    .child(drop(
                        format!("creatorPic-{i}"),
                        if s.picture { "image" } else { "add_photo_alternate" },
                        if s.picture { L!("Превью выбрано") } else { L!("Выбрать превью") },
                        L!("Картинка или видео: PNG, JPG, WebP, GIF, MP4, WebM"),
                        s.picture,
                        true,
                        pic_img,
                        cx,
                    )),
            );
            col = col.child(block);
        }
        col.into_any_element()
    }

    fn creator_mod_step(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let cats: Vec<Choice> = self.creator_categories().into_iter().map(|c| Choice { value: c.0, label: c.1 }).collect();
        let subcats: Vec<Choice> = self.creator.opts.as_ref().and_then(|o| o.subcats.get(&d.category)).map(|l| l.iter().map(|c| Choice { value: c.0.clone(), label: c.1.clone() }).collect()).unwrap_or_default();
        let heroes: Vec<Choice> = self.catalog.heroes.iter().map(|h| Choice { value: h.clone(), label: h.clone() }).collect();
        let hero_cat = is_hero_category(&d.category);
        let limit = name_limit(&d.hero);
        let mut pickers = div().flex().flex_wrap().gap(px(10.));
        pickers = pickers.child(self.dropdown(
            "creatorCategory",
            "category",
            &d.category,
            Some(L!("Выбери категорию")),
            None,
            cats,
            |this, category, cx| {
                let mut f = json!({ "category": category, "subcategory": "", "tags": {} });
                if !is_hero_category(&category) {
                    f["hero"] = json!("");
                }
                this.creator_set(f, cx);
            },
            cx,
        ));
        if !subcats.is_empty() {
            pickers = pickers.child(self.dropdown("creatorSubcategory", "account_tree", &d.subcategory, Some(L!("Выбери подкатегорию")), None, subcats, |this, v, cx| this.creator_set(json!({ "subcategory": v }), cx), cx));
        }
        if hero_cat && !heroes.is_empty() {
            pickers = pickers.child(self.dropdown("creatorHero", "person", &d.hero, Some(L!("Выбери героя")), None, heroes, |this, v, cx| this.creator_set(json!({ "hero": v }), cx), cx));
        }
        let name_in = self.creator.inputs.clone().map(|i| i.name);
        let typed = name_in.as_ref().map(|n| n.read(cx).text().chars().count()).unwrap_or(0);
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(pickers)
            .child(
                field(L!("Название"))
                    .children(name_in.map(|n| input_box(&n)))
                    .child(div().text_size(px(11.)).text_color(muted()).child(format!("{typed}/{limit}"))),
            )
            .into_any_element()
    }

    fn creator_details_step(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let opts = self.creator.opts.clone().unwrap_or_default();
        let tag_list = opts.tags.get(&d.category).cloned().unwrap_or_default();
        let slots = opts.slot_tags.get(&d.category).cloned().unwrap_or_default();
        let chip = |key: &str, label: &str, cx: &mut Context<Self>| {
            let (k, on, tags, slots) = (key.to_string(), d.tags.get(key) == Some(&true), d.tags.clone(), slots.clone());
            fchip(gpui::SharedString::from(format!("creatorTag-{key}")), if on { Some("check") } else { None }, label.to_string(), on).on_click(cx.listener(move |this, _, _, cx| {
                let mut next: serde_json::Map<String, Value> = tags.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
                next.insert(k.clone(), json!(!on));
                // a hero item has exactly one slot, so picking one puts the others down
                if slots.contains(&k) && !on {
                    for o in slots.iter().filter(|o| **o != k) {
                        next.insert(o.clone(), json!(false));
                    }
                }
                this.creator_set(json!({ "tags": next }), cx);
            }))
        };
        let slot_chips: Vec<_> = tag_list.iter().filter(|t| slots.contains(&t.0)).map(|t| chip(&t.0, &t.1, cx)).collect();
        let other_chips: Vec<_> = tag_list.iter().filter(|t| !slots.contains(&t.0)).map(|t| chip(&t.0, &t.1, cx)).collect();
        let inputs = self.creator.inputs.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .when(!slot_chips.is_empty(), |c| c.child(field(format!("{} ({})", L!("Слот"), L!("ровно один"))).child(div().flex().flex_wrap().gap(px(8.)).children(slot_chips))))
            .when(!other_chips.is_empty(), |c| c.child(field(L!("Теги")).child(div().flex().flex_wrap().gap(px(8.)).children(other_chips))))
            .when(d.category.is_empty(), |c| c.child(div().text_size(px(12.)).text_color(muted()).child(L!("Теги появятся, когда выберешь категорию на шаге «Мод»."))))
            .children(inputs.clone().map(|i| field(L!("Описание")).child(input_box(&i.description))))
            .when(takes_video(&d.category), |c| c.children(inputs.map(|i| field(format!("{} (YouTube)", L!("Превью-видео"))).child(input_box(&i.video)))))
            .into_any_element()
    }

    fn creator_credits_step(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let opts = self.creator.opts.clone().unwrap_or_default();
        let inputs = self.creator.inputs.clone();
        let norm = |s: &str| s.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        // a row of exclusive choices; a pick resets what hangs on it, in the text fields too
        let choices = |id: &'static str, items: Vec<(&'static str, String)>, current: &str, key: &'static str, reset: Vec<&'static str>, cx: &mut Context<Self>| {
            let mut row = div().flex().gap(px(8.));
            for (v, label) in items {
                let (reset, inp) = (reset.clone(), inputs.clone());
                row = row.child(fchip(format!("{id}-{v}"), None, label, current == v).on_click(cx.listener(move |this, _, _, cx| {
                    let mut f = serde_json::Map::new();
                    f.insert(key.into(), json!(v));
                    for r in &reset {
                        f.insert((*r).into(), json!(""));
                    }
                    if let Some(i) = &inp {
                        let (mine, theirs) = if reset.contains(&"author") { (&i.author, &i.author_url) } else { (&i.extra_name, &i.extra_url) };
                        for e in [mine, theirs] {
                            e.update(cx, |t, cx| t.set_text("", cx));
                        }
                    }
                    this.creator_set(Value::Object(f), cx);
                })));
            }
            row
        };
        let hint = |t: String| div().flex().items_center().gap(px(6.)).text_size(px(11.5)).text_color(muted()).child(icon("info", 14.)).child(t);
        let author_list: Vec<Choice> = opts.authors.iter().map(|a| Choice { value: a.clone(), label: a.clone() }).collect();
        let extra_src = d.extra_mode == "source";
        let extra_list: Vec<Choice> = (if extra_src { &opts.sources } else { &opts.authors }).iter().filter(|a| norm(a) != norm(&d.author)).map(|a| Choice { value: a.clone(), label: a.clone() }).collect();
        let mut author = field(L!("Автор")).child(choices("creatorAm", vec![("existing", L!("Существующий")), ("new", L!("Новый")), ("skip", L!("Нет"))], &d.author_mode, "authorMode", vec!["author", "authorUrl"], cx));
        if d.author_mode == "existing" {
            author = author.child(self.dropdown("creatorAuthorExisting", "person", &d.author, Some(L!("Выбери автора")), None, author_list, |this, v, cx| this.creator_set(json!({ "author": v }), cx), cx));
        }
        if d.author_mode == "new" {
            author = author.children(inputs.clone().map(|i| div().flex().flex_col().gap(px(8.)).child(input_box(&i.author)).child(input_box(&i.author_url))));
            if !d.author.is_empty() && opts.authors.iter().any(|a| norm(a) == norm(&d.author)) {
                author = author.child(hint(L!("Такой автор уже есть в каталоге — выбери «Существующий»")));
            }
        }
        let mut extra = field(format!("{} ({})", L!("Дополнительная ссылка"), L!("необязательно")))
            .child(choices("creatorEm", vec![("none", L!("Нет")), ("author", L!("Соавтор")), ("source", L!("Источник")), ("modded", L!("Доработано"))], &d.extra_mode, "extraMode", vec!["extraName", "extraUrl"], cx));
        if d.extra_mode != "none" {
            extra = extra.child(choices("creatorEo", vec![("existing", L!("Существующий")), ("new", L!("Новый"))], &d.extra_origin, "extraOrigin", vec!["extraName", "extraUrl"], cx));
            if d.extra_origin == "existing" {
                let first = if extra_src { L!("Выбери источник") } else { L!("Выбери автора") };
                extra = extra.child(self.dropdown("creatorExtraExisting", "link", &d.extra_name, Some(first), None, extra_list, |this, v, cx| this.creator_set(json!({ "extraName": v }), cx), cx));
            } else {
                extra = extra.children(inputs.clone().map(|i| div().flex().flex_col().gap(px(8.)).child(input_box(&i.extra_name)).child(input_box(&i.extra_url))));
                let pool = if extra_src { &opts.sources } else { &opts.authors };
                if !d.extra_name.is_empty() && pool.iter().any(|a| norm(a) == norm(&d.extra_name)) {
                    extra = extra.child(hint(if extra_src { L!("Такой источник уже есть в каталоге — выбери «Существующий»") } else { L!("Такой автор уже есть в каталоге — выбери «Существующий»") }));
                }
            }
            if !d.extra_name.is_empty() && norm(&d.extra_name) == norm(&d.author) {
                extra = extra.child(hint(L!("Автор не может быть указан дважды")));
            }
        }
        div().flex().flex_col().gap(px(16.)).child(author).child(extra).into_any_element()
    }

    fn creator_review_step(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let cats = self.creator_categories();
        let tag_map = self.creator.opts.as_ref().and_then(|o| o.tags.get(&d.category)).cloned().unwrap_or_default();
        let mut tags: Vec<String> = tag_map.iter().filter(|t| d.tags.get(&t.0) == Some(&true)).map(|t| t.1.clone()).collect();
        tags.sort();
        let cat = [cats.iter().find(|c| c.0 == d.category).map(|c| c.1.clone()).unwrap_or_default(), d.hero.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        let files = d
            .styles
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let got = [if s.vpk { "VPK".to_string() } else { String::new() }, if s.picture { L!("картинка") } else { String::new() }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" + ");
                format!("{}: {}", if s.label.is_empty() { L!("Стиль {0}", i + 1) } else { s.label.clone() }, if got.is_empty() { "—".to_string() } else { got })
            })
            .collect::<Vec<_>>()
            .join("; ");
        let who = if d.author_mode == "skip" { L!("Аноним") } else { d.author.clone() };
        let row = |key: &'static str, label: String, value: String, step: usize, cx: &mut Context<Self>| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().w(px(110.)).text_color(muted()).text_size(px(12.5)).child(label))
                .child(div().flex_1().min_w_0().child(if value.is_empty() { "—".to_string() } else { value }))
                .child(
                    div().id(gpui::SharedString::from(format!("creatorEdit-{key}-{}", cx.entity_id()))).cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.creator_go(step, cx))).child(icon("edit", 15.).text_color(muted())),
                )
        };
        let extra_label = match d.extra_mode.as_str() {
            "author" => L!("Соавтор"),
            "source" => L!("Источник"),
            _ => L!("Доработано"),
        };
        let send = self.creator_send_block(d, L!("Отправить в каталог"), true, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(row("name", L!("Название"), d.name.clone(), 1, cx))
                    .child(row("cat", L!("Категория"), cat, 1, cx))
                    .child(row("files", L!("Файлы"), files, 0, cx))
                    .child(row("tags", L!("Теги"), tags.join(", "), 2, cx))
                    .child(row("author", L!("Автор"), who, 3, cx))
                    .when(d.extra_mode != "none", |c| c.child(row("extra", extra_label, d.extra_name.clone(), 3, cx))),
            )
            .child(send)
            .child(div().text_size(px(11.5)).text_color(muted()).child(L!("Отправка идёт через API каталога: каждый стиль уходит своим zip с одним VPK, рядом WebP-превью 854×480. Архив для ведущего собирается так же, как у PreMod.")))
            .into_any_element()
    }

    /// UpdatePanel: the mod as the catalog lists it, and three things to do.
    pub fn creator_update_panel(&mut self, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let (cat, name) = d.replaces.clone().unwrap_or_default();
        let card = self.catalog.categories.iter().find(|c| c.id == cat).and_then(|c| c.mods.iter().find(|m| same_mod(&m.name, &name)).map(|m| (c.label.to_string(), m.preview.clone(), m.styles.len(), m.date)));
        let (label, preview, styles) = card.map(|c| (c.0, c.1, c.2)).unwrap_or_default();
        let cover = self.cover_in(preview.as_deref(), 8., cx);
        let style = d.styles.first().cloned().unwrap_or_default();
        let busy = self.creator.busy;
        let heroes: Vec<Choice> = self.catalog.heroes.iter().map(|h| Choice { value: h.clone(), label: h.clone() }).collect();
        let needs_hero = is_hero_category(&d.category) && d.hero.is_empty() && !heroes.is_empty();
        let block = |n: usize, done: bool, title: String| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().size(px(26.)).flex().items_center().justify_center().rounded_full().bg(if done { installed() } else { primary_dim() }).child(if done { icon("check", 15.).text_color(bg_deep()).into_any_element() } else { div().font_weight(FontWeight::BOLD).child(n.to_string()).into_any_element() }))
                .child(div().font_family(HEAD).font_weight(FontWeight::BOLD).child(title))
        };
        let drop = |id: &'static str, picture: bool, done: bool, ic: &'static str, title: String, sub: String, cx: &mut Context<Self>| {
            let did = d.id.clone();
            div()
                .id(id)
                .p(px(14.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_dashed()
                .border_color(if done { alpha(installed(), 0.5) } else { border_strong() })
                .when(busy, |b| b.opacity(0.5))
                .when(!busy, |b| b.cursor_pointer().lit(surface_hover(), None).on_click(cx.listener(move |this, _, _, cx| this.creator_attach(did.clone(), 0, picture, cx))))
                .child(icon(ic, 26.).text_color(if done { installed() } else { primary() }))
                .child(div().font_weight(FontWeight::BOLD).text_size(px(13.)).child(title))
                .child(div().text_size(px(11.5)).text_color(muted()).child(sub))
        };
        let id = d.id.clone();
        let send = self.creator_send_block(d, L!("Отправить обновление"), false, cx);
        let check = self.creator_check(d);
        let side = div()
            .w(px(250.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div().p(px(10.)).flex().flex_col().gap(px(6.)).rounded(px(RADIUS_MD)).border_1().border_color(border()).bg(surface())
                    .child(div().w_full().h(px(130.)).rounded(px(8.)).overflow_hidden().bg(surface_hover()).child(cover))
                    .child(div().font_weight(FontWeight::BOLD).truncate().child(name.clone()))
                    .child(div().text_size(px(11.5)).text_color(muted()).child(label)),
            )
            .child(div().text_size(px(11.5)).text_color(muted()).child(L!("Сейчас в каталоге. Обновление заменит этот мод под тем же названием, когда его примут.")))
            .when(styles > 1, |c| c.child(div().text_size(px(11.5)).text_color(warning()).child(L!("Каталог принимает обновление одним файлом: он заменит основной стиль"))))
            .child(btn("creatorDeleteBtn", Btn::Ghost, Size::Sm, Some("delete"), L!("Удалить черновик")).on_click(cx.listener(move |this, _, window, cx| this.creator_remove(id.clone(), window, cx))));
        div()
            .flex()
            .gap(px(22.))
            .child(side)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(block(1, style.vpk, L!("Новый VPK")))
                    .child(drop("creatorUpdVpk", false, style.vpk, if style.vpk { "task" } else { "upload_file" }, if style.vpk { L!("VPK выбран") } else { L!("Выбрать VPK") }, if style.vpk { L!("Нажми, чтобы заменить") } else { L!("Файл .vpk новой версии мода") }, cx))
                    .child(block(2, style.picture, L!("Картинка")))
                    .child(drop("creatorUpdPic", true, style.picture, if style.picture { "image" } else { "add_photo_alternate" }, if style.picture { L!("Превью выбрано") } else { L!("Выбрать превью") }, L!("PNG, JPG, WebP или GIF (первый кадр). Видео каталог не примет"), cx))
                    .child(div().text_size(px(12.)).text_color(muted()).child(L!("Каталог берёт новое превью с каждым обновлением: покажи, как мод выглядит теперь.")))
                    .child(block(3, false, L!("Отправка")))
                    .when(needs_hero, |c| c.child(self.dropdown("creatorUpdHero", "person", &d.hero, Some(L!("Выбери героя")), None, heroes, |this, v, cx| this.creator_set(json!({ "hero": v }), cx), cx)))
                    .child(check)
                    .child(send),
            )
            .into_any_element()
    }
}
