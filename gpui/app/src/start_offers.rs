//! The windows the app opens by itself at start (renderer/app.ts, the end of the start): the 18+
//! question (core/adult.ts), what the version now running brought (ui/dialog.ts showWhatsNew), the
//! word about the usage statistics (ui/telemetry.ts offerTelemetryNotice) and, from the third
//! start, the request to support the project (ui/support.ts,
//! crates/mm-core/src/app/support_prompt.rs). In that order, one at a time, each once the one
//! before it is answered; asked once a start, after the catalog is in.

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, FontWeight};
use serde_json::{json, Value};

use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::pages::widgets::{band, btn, framed, headed, tile, Btn, Size};
use crate::theme::*;
use crate::{Shell, L};

const REPO_URL: &str = "https://github.com/dota2modmanager/dota2-mod-manager";
const DONATE_URL: &str = "https://github.com/dota2modmanager/dota2-mod-manager#support-thefleece";
const DONATE_URL_RU: &str = "https://github.com/dota2modmanager/dota2-mod-manager/blob/main/README.ru.md#%D0%BF%D0%BE%D0%B4%D0%B4%D0%B5%D1%80%D0%B6%D0%B0%D1%82%D1%8C-thefleece";
const SITE_URL: &str = "https://dota2modmanager.com";
/// how long the support window's closing buttons wait when it opened by itself (tokens.css --dur-wait)
const WAIT: Duration = Duration::from_secs(3);

pub enum Offer {
    /// the language, on the first start (ui/language.ts showLanguagePicker); the one being applied
    Language(Option<&'static str>),
    /// "Show 18+ mods?", with how many the catalog has
    Adult(usize),
    /// the statistics notice; the ping folded open under it once asked for
    Telemetry { ping: Option<String> },
    /// the support request, opened at this moment; whether one of its actions already answered
    Support { at: Instant, answered: bool },
}

/// "5 mods", in the language of the window.
pub fn mods_word(n: usize) -> String {
    format!("{n} {}", crate::i18n::plural(n as i64, "мод", "мода", "модов"))
}

/// Whether the 18+ question still needs asking: never answered, and something to ask about.
pub fn adult_unanswered(settings: &Value, adult_mods: usize) -> bool {
    !settings["showAdult"].is_boolean() && adult_mods > 0
}

/// What the version now running brought, for a copy that ran another before it: the app updates
/// itself, so this is where a person learns of it. None on a first start and once it was shown.
pub fn unseen_notes(answer: &Value) -> Option<(String, String)> {
    let notes = answer["notes"].as_str().unwrap_or("");
    let due = answer["unseen"].as_bool() == Some(true) && !crate::pages::full_notes(notes).is_empty();
    due.then(|| (answer["version"].as_str().unwrap_or("").to_string(), notes.to_string()))
}

/// Whether the statistics word still needs saying: not seen, on a build that sends them.
pub fn telemetry_unseen(settings: &Value, preview: &Value) -> bool {
    settings["telemetryNoticeSeen"].as_bool() != Some(true) && preview["official"].as_bool() == Some(true)
}

impl Shell {
    /// Once a start, after the first catalog: whatever of the three is due.
    pub fn start_offers(&mut self, cx: &mut Context<Self>) {
        if self.offers_started || cfg!(feature = "ui-live") {
            return;
        }
        self.offers_started = true;
        self.call("settings:get", vec![], cx, |this, r, cx| {
            let settings = r.unwrap_or(Value::Null);
            if settings["langPromptSeen"].as_bool() != Some(true) {
                this.show_offer(Offer::Language(None), cx);
                return;
            }
            this.offer_adult(settings, cx);
        });
    }

    fn offer_adult(&mut self, settings: Value, cx: &mut Context<Self>) {
        let adult = self.catalog.categories.iter().flat_map(|c| c.mods.iter()).filter(|m| m.adult()).count();
        if adult_unanswered(&settings, adult) {
            self.show_offer(Offer::Adult(adult), cx);
        } else {
            self.offer_notes(settings, cx);
        }
    }

    fn offer_notes(&mut self, settings: Value, cx: &mut Context<Self>) {
        let code = match crate::i18n::lang() {
            crate::i18n::Lang::Ru => "ru",
            crate::i18n::Lang::En => "en",
            crate::i18n::Lang::Zh => "zh-CN",
        };
        self.call("app:notes", vec![json!(code)], cx, move |this, r, cx| {
            let Ok(answer) = r else { return this.offer_telemetry(settings, false, cx) };
            if let Some((version, notes)) = unseen_notes(&answer) {
                // seen once it is closed: quitting under it shows it again
                this.dialog = Some(crate::pages::notes_dialog(version, &notes).on_closed(move |this, cx| {
                    this.call("app:notesSeen", vec![], cx, |_, _, _| {});
                    this.offer_telemetry(settings.clone(), true, cx);
                }));
                return;
            }
            // a version without notes stays unseen, and one already seen is only written down
            if answer["notes"].as_str().is_some_and(|n| !n.is_empty()) {
                this.call("app:notesSeen", vec![], cx, |_, _, _| {});
            }
            this.offer_telemetry(settings, false, cx);
        });
    }

    pub fn show_offer(&mut self, o: Offer, cx: &mut Context<Self>) {
        self.offer = Some(o);
        cx.notify();
        self.answer_by_itself(cx);
    }

    /// MM_GPUI_OFFER_ANSWERS=<answer>,...: each window that opens is answered by the next one a
    /// few seconds after it shows (en|ru|zh-CN, yes|no, go, later|done), so a sandbox run can
    /// walk the whole start without a hand on the window.
    fn answer_by_itself(&mut self, cx: &mut Context<Self>) {
        let Ok(all) = std::env::var("MM_GPUI_OFFER_ANSWERS") else { return };
        let Some(answer) = all.split(',').map(str::trim).filter(|a| !a.is_empty()).nth(self.offers_answered) else { return };
        self.offers_answered += 1;
        let answer = answer.to_string();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAIT + Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| match (&this.offer, answer.as_str()) {
                (Some(Offer::Language(_)), "en") => this.pick_language("en", cx),
                (Some(Offer::Language(_)), "ru") => this.pick_language("ru", cx),
                (Some(Offer::Language(_)), "zh-CN") => this.pick_language("zh-CN", cx),
                (Some(Offer::Adult(_)), "yes") => this.answer_adult(true, cx),
                (Some(Offer::Adult(_)), "no") => this.answer_adult(false, cx),
                (Some(Offer::Telemetry { .. }), _) => this.telemetry_seen(cx),
                (Some(Offer::Support { .. }), "done") => this.support_answer("done", true, cx),
                (Some(Offer::Support { .. }), _) => this.support_answer("later", true, cx),
                _ => {}
            });
        })
        .detach();
    }

    /// What was put in words once and kept, put again in the language just picked: the search's
    /// grey line, the catalog's section names (read with the catalog), Home's notes.
    pub fn relocalize(&mut self, cx: &mut Context<Self>) {
        let hint = crate::L!("Поиск модов…");
        self.search_input.update(cx, |input, cx| input.set_placeholder(hint, cx));
        self.load_catalog(false, cx);
        self.load_home(cx);
        // why ReShuffle is grey comes from the core, in the app's language
        self.refresh_shuffle(cx);
    }

    /// The language picked: applied at once, remembered, and the start goes on in it.
    fn pick_language(&mut self, code: &'static str, cx: &mut Context<Self>) {
        if matches!(self.offer, Some(Offer::Language(Some(_)))) {
            return;
        }
        self.offer = Some(Offer::Language(Some(code)));
        crate::i18n::set_lang(code);
        cx.notify();
        self.call("settings:set", vec![json!("uiLang"), json!(code)], cx, |this, _, cx| {
            this.call("settings:set", vec![json!("langPromptSeen"), json!(true)], cx, |this, _, cx| {
                this.offer = None;
                this.load_settings(cx);
                this.relocalize(cx);
                this.call("settings:get", vec![], cx, |this, r, cx| this.offer_adult(r.unwrap_or(Value::Null), cx));
            });
        });
    }

    /// `quiet` as for `offer_support`.
    fn offer_telemetry(&mut self, settings: Value, quiet: bool, cx: &mut Context<Self>) {
        self.call("telemetry:preview", vec![], cx, move |this, r, cx| {
            if r.as_ref().is_ok_and(|p| telemetry_unseen(&settings, p)) {
                this.show_offer(Offer::Telemetry { ping: None }, cx);
            } else {
                this.offer_support(quiet, cx);
            }
        });
    }

    /// `quiet`: this start already showed a window of its own, and two in a row read as spam.
    /// Asked every start all the same, because asking is what counts the launch.
    fn offer_support(&mut self, quiet: bool, cx: &mut Context<Self>) {
        self.call("support:state", vec![], cx, move |this, r, cx| {
            if !quiet && r.is_ok_and(|v| v["due"].as_bool() == Some(true)) {
                this.show_offer(Offer::Support { at: Instant::now(), answered: false }, cx);
                // the closing buttons come alive after the wait
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(WAIT).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        });
    }

    fn answer_adult(&mut self, on: bool, cx: &mut Context<Self>) {
        self.offer = None;
        cx.notify();
        let next = |this: &mut Shell, cx: &mut Context<Shell>| {
            this.call("settings:get", vec![], cx, |this, r, cx| this.offer_notes(r.unwrap_or(Value::Null), cx));
        };
        self.settings.show_adult = on;
        self.call("settings:set", vec![json!("showAdult"), json!(on)], cx, move |this, r, cx| {
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
            this.load_settings(cx);
            next(this, cx);
        });
    }

    fn telemetry_seen(&mut self, cx: &mut Context<Self>) {
        self.offer = None;
        cx.notify();
        self.call("settings:set", vec![json!("telemetryNoticeSeen"), json!(true)], cx, |this, _, cx| this.offer_support(true, cx));
    }

    fn telemetry_ping(&mut self, cx: &mut Context<Self>) {
        if let Some(Offer::Telemetry { ping: Some(_) }) = &self.offer {
            self.offer = Some(Offer::Telemetry { ping: None });
            cx.notify();
            return;
        }
        self.call("telemetry:preview", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                if let Some(Offer::Telemetry { ping }) = &mut this.offer {
                    *ping = Some(serde_json::to_string_pretty(&v["ping"]).unwrap_or_default());
                }
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// One answer per window: an action clicked first is the answer, whatever closes it after.
    fn support_answer(&mut self, choice: &'static str, close: bool, cx: &mut Context<Self>) {
        if let Some(Offer::Support { answered, .. }) = &mut self.offer
            && !*answered {
                *answered = true;
                self.call("support:choose", vec![json!(choice)], cx, |_, _, _| {});
            }
        if close {
            self.offer = None;
        }
        cx.notify();
    }

    fn support_open(&self) -> bool {
        matches!(self.offer, Some(Offer::Support { at, .. }) if at.elapsed() >= WAIT)
    }

    /// The window of the offer on screen, over everything but the toasts.
    pub fn offer_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offer = self.offer.as_ref()?;
        let (id, inner) = match offer {
            Offer::Language(busy) => ("langPickBox", self.language_box(busy.is_some(), cx)),
            Offer::Adult(n) => ("adultBox", self.adult_box(*n, cx)),
            Offer::Telemetry { ping } => ("telemetryBox", self.telemetry_box(ping.as_deref(), cx)),
            Offer::Support { .. } => ("supportAutoBox", self.support_box(cx)),
        };
        Some(self.offer_overlay(id, inner.into_any_element()))
    }

    /// The dark behind an offer's box, and what a press on it means.
    fn offer_overlay(&self, id: &'static str, inner: AnyElement) -> AnyElement {
            crate::toast_tray::covering()
                .id("offerOverlay")
                .named(|| Mark::new("dialog-offer").text(id).over())
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                .occlude()
                // no way past it but its own buttons: a press outside does nothing, and Escape neither
                // (match_dialog.rs `escape`)
                .child(inner)
                .into_any_element()
    }

    fn language_box(&self, busy: bool, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        // each by its own name, whatever the window speaks
        const LANGS: [(&str, &str, &str); 3] = [("en", "EN", "English"), ("ru", "RU", "Русский"), ("zh-CN", "ZH", "简体中文")];
        // a letter of each language, faint behind the title
        let letter = |l: &'static str, size: f32| {
            div().absolute().font_family(HEAD).font_weight(FontWeight::EXTRA_BOLD).text_size(px(size)).line_height(gpui::relative(1.)).text_color(alpha(primary(), 0.13)).child(l)
        };
        let head = div()
            .relative()
            .flex_none()
            .overflow_hidden()
            .rounded_t(px(RADIUS_LG - 1.5))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(18.))
            .px(px(30.))
            .pt(px(38.))
            .pb(px(30.))
            .border_b_1()
            .border_color(alpha(primary(), 0.25))
            .bg(gpui::linear_gradient(180., gpui::linear_color_stop(alpha(primary(), 0.30), 0.), gpui::linear_color_stop(alpha(accent(), 0.05), 1.)))
            .child(letter("A", 104.).left(px(26.)).top(px(14.)))
            .child(letter("Я", 88.).right(px(88.)).top(px(-12.)))
            .child(letter("文", 72.).right(px(16.)).top(px(62.)))
            .child(tile("translate", 76., primary()).border_1().border_color(alpha(primary(), 0.45)).shadow(vec![light_of(alpha(primary(), 0.35), 0., 0., 36.)]))
            .child(div().font_family(HEAD).font_weight(FontWeight::EXTRA_BOLD).text_size(px(TEXT_XL)).line_height(gpui::relative(1.25)).child("Choose your language"));
        let list = div().flex().flex_col().gap(px(14.)).px(px(28.)).pt(px(26.)).pb(px(30.)).children(LANGS.iter().map(|&(code, badge, name)| {
            div()
                .id(code)
                .group("lang")
                .w_full()
                .p(px(16.))
                .flex()
                .items_center()
                .gap(px(16.))
                .rounded(px(RADIUS_MD))
                .bg(surface())
                .border_1()
                .border_color(border())
                .when(busy, |d| d.opacity(0.5))
                .when(!busy, |d| {
                    d.cursor_pointer()
                        .lit(primary_dim(), Some(alpha(primary(), 0.55)))
                        .on_click(cx.listener(move |this, _, _, cx| this.pick_language(code, cx)))
                })
                .child(
                    div()
                        .size(px(52.))
                        .flex_none()
                        .rounded(px(RADIUS_SM))
                        .bg(gpui::linear_gradient(135., gpui::linear_color_stop(alpha(primary(), 0.34), 0.), gpui::linear_color_stop(alpha(accent(), 0.14), 1.)))
                        .border_1()
                        .border_color(alpha(primary(), 0.30))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(HEAD)
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_size(px(TEXT_MD))
                        .text_color(primary())
                        .child(badge),
                )
                .child(div().flex_1().text_center().text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(name))
                // as wide as the badge, so the name stands in the middle of the row
                .child(div().w(px(52.)).flex_none().flex().justify_center().text_color(faint()).group_hover("lang", |d| d.text_color(primary())).child(icon("chevron_right", 24.)))
        }));
        framed("langPickBox", 460., vec![head.into_any_element(), list.into_any_element()])
    }

    fn adult_box(&self, n: usize, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        headed(
            "adultBox",
            600.,
            "18_up_rating",
            L!("Показывать моды 18+?"),
            L!("Спрашиваем один раз, ответ можно поменять в настройках"),
            vec![
                div()
                    .text_size(px(TEXT_BASE))
                    .child(L!(
                        "В каталоге {0} для взрослых: откровенные модели героев. Пока ты не ответишь, их не видно ни в каталоге, ни в поиске.",
                        mods_word(n)
                    ))
                    .into_any_element(),
                div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Уже установленные моды это не трогает.")).into_any_element(),
            ],
            vec![
                btn("adultNo", Btn::Plain, Size::Md, None, L!("Не показывать")).on_click(cx.listener(|this, _, _, cx| this.answer_adult(false, cx))).into_any_element(),
                btn("adultYes", Btn::Primary, Size::Md, None, L!("Мне есть 18, показывать")).on_click(cx.listener(|this, _, _, cx| this.answer_adult(true, cx))).into_any_element(),
            ],
        )
    }

    fn telemetry_box(&self, ping: Option<&str>, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let col = |ic: &'static str, colour: gpui::Rgba, title: String, lines: Vec<String>| {
            div()
                .flex_1()
                .min_w(px(220.))
                .flex()
                .flex_col()
                .gap(px(9.))
                .p(px(18.))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(alpha(colour, 0.30))
                .bg(alpha(colour, 0.07))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(tile(ic, 32., colour))
                        .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title)),
                )
                .children(lines.into_iter().map(|l| {
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .text_size(px(TEXT_SM))
                        .line_height(gpui::relative(1.45))
                        .child(div().flex_none().mt(px(7.)).size(px(5.)).rounded_full().bg(alpha(colour, 0.75)))
                        .child(div().flex_1().min_w_0().child(l))
                }))
        };
        let words = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(18.))
                    .child(col(
                        "upload",
                        primary(),
                        L!("Уходит само"),
                        vec![
                            L!("версия приложения, система и язык"),
                            L!("сколько модов включено и какие из них из каталога"),
                            L!("какими функциями пользовались и сколько раз"),
                            L!("на каких героях подобраны предметы"),
                            L!("если приложение упало: текст ошибки и конец журнала"),
                            L!("случайный номер установки, чтобы считать людей, а не запуски"),
                        ],
                    ))
                    .child(col(
                        "shield",
                        success(),
                        L!("Не уходит никогда"),
                        vec![
                            L!("имя, Discord ID и Steam ID (IP-адрес не сохраняется)"),
                            L!("пути к папкам и названия твоих собственных модов"),
                            L!("скриншоты и полный отчёт: только по кнопке «Сообщить о проблеме»"),
                        ],
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(TEXT_SM))
                    .text_color(muted())
                    .child(L!("Всё это выключается в Настройки → Приватность."))
                    .child(
                        div()
                            .id("telemetryShow")
                            .text_color(primary())
                            .underline()
                            .cursor_pointer()
                            .child(L!("Что именно уходит"))
                            .on_click(cx.listener(|this, _, _, cx| this.telemetry_ping(cx))),
                    ),
            )
            .when_some(ping, |d, p| {
                d.child(
                    div()
                        .id("telemetryPing")
                        .max_h(px(260.))
                        .overflow_y_scroll()
                        .p(px(10.))
                        .rounded(px(RADIUS_SM))
                        .bg(bg_elev())
                        .font_family(mono())
                        .text_size(px(TEXT_XS))
                        .child(p.to_string()),
                )
            });
        let go = btn("telemetryGo", Btn::Primary, Size::Md, None, L!("Продолжить")).on_click(cx.listener(|this, _, _, cx| this.telemetry_seen(cx)));
        headed(
            "telemetryBox",
            780.,
            "monitoring",
            L!("Статистика и отчёты о падениях"),
            L!("Чтобы чинить то, что ломается у вас, а не только у нас."),
            vec![words.into_any_element()],
            vec![go.into_any_element()],
        )
    }

    fn support_box(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let open = self.support_open();
        let star = btn("supportAutoStar", Btn::Primary, Size::Md, Some("star"), L!("Поставить звезду")).on_click(cx.listener(|this, _, _, cx| {
            this.support_answer("done", false, cx);
            this.open_external(REPO_URL, cx);
        }));
        let copy = btn("supportAutoCopy", Btn::Plain, Size::Md, Some("link"), L!("Скопировать ссылку")).on_click(cx.listener(|this, _, _, cx| {
            this.support_answer("done", false, cx);
            cx.write_to_clipboard(ClipboardItem::new_string(SITE_URL.into()));
            this.toast(L!("Ссылка скопирована"), ToastKind::Ok, cx);
        }));
        let closing = |id: &'static str, label: String, choice: &'static str| {
            btn(id, Btn::Plain, Size::Md, None, label)
                .when(!open, |d| d.opacity(0.45))
                .when(open, |d| d.on_click(cx.listener(move |this, _, _, cx| this.support_answer(choice, true, cx))))
        };
        let closing = [closing("supportLater", L!("Напомнить позже"), "later").into_any_element(), closing("supportDone", L!("Уже сделано"), "done").into_any_element()];
        let donate = self.donate_button("supportAutoDonate", cx).on_click(cx.listener(|this, _, _, cx| this.support_answer("done", false, cx)));
        self.support_window("supportAutoBox", star, copy, donate, closing.into())
    }

    /// The part of the README with TheFleece's own donation pages, in the reader's language.
    pub fn donate_button(&self, id: &'static str, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let url = if crate::i18n::lang() == crate::i18n::Lang::Ru { DONATE_URL_RU } else { DONATE_URL };
        btn(id, Btn::Plain, Size::Md, Some("open_in_new"), L!("Поддержать донатом")).on_click(cx.listener(move |this, _, _, cx| this.open_external(url, cx)))
    }

    /// The request to support the project: opened by the start here, and by a press in Settings.
    pub fn support_window(&self, id: &'static str, star: gpui::Stateful<gpui::Div>, copy: gpui::Stateful<gpui::Div>, donate: gpui::Stateful<gpui::Div>, closing: Vec<AnyElement>) -> gpui::Stateful<gpui::Div> {
        let card = |ic: &'static str, title: String, aside: Option<String>, desc: String, button: gpui::Stateful<gpui::Div>| {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .p(px(20.))
                .rounded(px(RADIUS_MD))
                .border_1()
                .child(tile(ic, 48., primary()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(10.))
                                .child(div().font_family(HEAD).text_size(px(TEXT_LG)).line_height(gpui::relative(1.3)).font_weight(FontWeight::BOLD).child(title))
                                .children(aside.map(|a| div().flex().items_center().gap(px(4.)).px(px(9.)).rounded_full().bg(alpha(primary(), 0.16)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(primary()).child(icon("star", 13.)).child(a))),
                        )
                        .child(div().text_size(px(14.)).text_color(muted()).child(desc)),
                )
                .child(button)
        };
        let stars = self.home.stars.map(|n| crate::i18n::number(n as i64));
        let ghost = div().right(px(26.)).top(px(-26.)).child(icon("favorite", 190.));
        framed(
            id,
            760.,
            vec![
                band(ghost, "favorite", L!("Спасибо, что ты с нами"), L!("Нравится Mod Manager?"))
                    .child(div().mt(px(4.)).max_w(px(500.)).text_size(px(TEXT_BASE)).text_color(muted()).child(L!(
                        "Мы делаем его для таких же игроков, как ты. Твоя поддержка показывает, что всё это не зря."
                    )))
                    .into_any_element(),
                div()
                    .id("supportBody")
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(30.))
                    .py(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        card(
                            "star",
                            L!("Поставь звезду на GitHub"),
                            stars,
                            L!("По звёздам проект находят игроки, разработчики и даже ИИ. Чем их больше, тем больше людей нам доверяют."),
                            star,
                        )
                        .border_color(alpha(primary(), 0.45))
                        .bg(gpui::linear_gradient(110., gpui::linear_color_stop(alpha(primary(), 0.22), 0.), gpui::linear_color_stop(alpha(accent(), 0.07), 1.))),
                    )
                    .child(
                        card(
                            "campaign",
                            L!("Расскажи о нас"),
                            None,
                            L!("Пост на Reddit, сообщение в Discord, комментарий под видео про моды: так приложение находят новые люди."),
                            copy,
                        )
                        .border_color(border())
                        .bg(surface()),
                    )
                    .child(
                        card(
                            "volunteer_activism",
                            L!("Поддержи лично TheFleece"),
                            None,
                            L!("Донат идёт лично разработчику и ничего не открывает: приложение бесплатное для всех."),
                            donate,
                        )
                        .border_color(border())
                        .bg(surface()),
                    )
                    .into_any_element(),
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .gap(px(10.))
                    .px(px(30.))
                    .py(px(16.))
                    .border_t_1()
                    .border_color(border())
                    .children(closing)
                    .into_any_element(),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_are_shown_after_an_update_and_not_on_a_first_start() {
        let answer = |unseen: bool, notes: &str| json!({ "version": "6.0.0", "notes": notes, "unseen": unseen });
        assert_eq!(unseen_notes(&answer(true, "- a")), Some(("6.0.0".into(), "- a".into())));
        assert_eq!(unseen_notes(&answer(false, "- a")), None);
        assert_eq!(unseen_notes(&json!({ "version": "6.0.0", "notes": null, "unseen": true })), None);
    }

    #[test]
    fn the_18_question_waits_for_an_answer_and_for_something_to_ask_about() {
        assert!(adult_unanswered(&json!({}), 5));
        assert!(!adult_unanswered(&json!({}), 0), "a catalog with no adult mod asks nothing");
        assert!(!adult_unanswered(&json!({ "showAdult": false }), 5), "no is an answer");
        assert!(!adult_unanswered(&json!({ "showAdult": true }), 5));
    }

    #[test]
    fn the_statistics_word_comes_once_and_only_where_they_go() {
        let sends = json!({ "official": true });
        assert!(telemetry_unseen(&json!({}), &sends));
        assert!(!telemetry_unseen(&json!({ "telemetryNoticeSeen": true }), &sends));
        assert!(!telemetry_unseen(&json!({}), &json!({ "official": false })), "a build that sends nothing says nothing");
    }
}
