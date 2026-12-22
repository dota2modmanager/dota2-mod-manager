//! The windows the app opens by itself at start (renderer/app.ts, the end of the start): the 18+
//! question (core/adult.ts), what the version now running brought (ui/dialog.ts showWhatsNew), the
//! word about the usage statistics (ui/telemetry.ts offerTelemetryNotice) and, from the third
//! start, the request to support the project (ui/support.ts,
//! crates/mm-core/src/app/support_prompt.rs). In that order, one at a time, each once the one
//! before it is answered; asked once a start, after the catalog is in.

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, FontWeight};
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::pages::widgets::{btn, Btn, Size};
use crate::theme::*;
use crate::{Shell, L};

const REPO_URL: &str = "https://github.com/dota2modmanager/dota2-mod-manager";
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
fn mods_word(n: usize) -> String {
    format!("{n} {}", crate::i18n::plural(n as i64, "мод", "мода", "модов"))
}

/// Whether the 18+ question still needs asking: never answered, and something to ask about.
pub fn adult_unanswered(settings: &Value, adult_mods: usize) -> bool {
    !settings["showAdult"].is_boolean() && adult_mods > 0
}

/// What the version now running brought, for a copy that ran another before it: the app updates
/// itself, so this is where a person learns of it. None on a first start and once it was shown.
pub fn unseen_notes(answer: &Value) -> Option<(String, Vec<String>)> {
    let points = crate::pages::full_notes(answer["notes"].as_str().unwrap_or(""));
    let due = answer["unseen"].as_bool() == Some(true) && !points.is_empty();
    due.then(|| (answer["version"].as_str().unwrap_or("").to_string(), points))
}

/// Whether the statistics word still needs saying: not seen, on a build that sends them.
pub fn telemetry_unseen(settings: &Value, preview: &Value) -> bool {
    settings["telemetryNoticeSeen"].as_bool() != Some(true) && preview["official"].as_bool() == Some(true)
}

impl Shell {
    /// Once a start, after the first catalog: whatever of the three is due.
    pub fn start_offers(&mut self, cx: &mut Context<Self>) {
        if self.offers_started {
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
            if let Some((version, points)) = unseen_notes(&answer) {
                // seen once it is closed: quitting under it shows it again
                this.dialog = Some(crate::pages::notes_dialog(version, points).on_closed(move |this, cx| {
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

    fn show_offer(&mut self, o: Offer, cx: &mut Context<Self>) {
        self.offer = Some(o);
        cx.notify();
        self.answer_by_itself(cx);
    }

    /// MM_GPUI_OFFER_ANSWERS=<answer>,...: each window that opens is answered by the next one a
    /// few seconds after it shows (en|ru|zh-CN, yes|no|none, go, later|done), so a sandbox run can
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
                (Some(Offer::Adult(_)), a) => this.answer_adult(match a { "yes" => Some(true), "no" => Some(false), _ => None }, cx),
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

    fn answer_adult(&mut self, on: Option<bool>, cx: &mut Context<Self>) {
        self.offer = None;
        cx.notify();
        let next = |this: &mut Shell, cx: &mut Context<Shell>| {
            this.call("settings:get", vec![], cx, |this, r, cx| this.offer_notes(r.unwrap_or(Value::Null), cx));
        };
        // closed without an answer: hidden, and asked again on the next start
        let Some(on) = on else { return next(self, cx) };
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
        let (id, width, body): (&'static str, f32, gpui::Div) = match offer {
            Offer::Language(busy) => ("langPickBox", 420., self.language_box(busy.is_some(), cx)),
            Offer::Adult(n) => ("adultBox", 520., self.adult_box(*n, cx)),
            Offer::Telemetry { ping } => ("telemetryBox", 620., self.telemetry_box(ping.as_deref(), cx)),
            Offer::Support { .. } => ("supportAutoBox", 560., self.support_box(cx)),
        };
        Some(
            div()
                .id("offerOverlay")
                .named(|| Mark::new("dialog-offer").text(id).over())
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                // outside: the 18+ question stays unanswered, the statistics word stays (it is read
                // once rather than brushed away), the support request means "later" once it may close
                .on_click(cx.listener(|this, _, _, cx| match this.offer {
                    Some(Offer::Adult(_)) => this.answer_adult(None, cx),
                    Some(Offer::Support { .. }) if this.support_open() => this.support_answer("later", true, cx),
                    _ => {}
                }))
                .child(
                    div()
                        .id(id)
                        .w(px(width))
                        .max_h(px(760.))
                        .overflow_y_scroll()
                        .p(px(24.))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(border_strong())
                        .rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.), shadow_of(alpha(primary(), 0.10), 0., 0., 50.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(body),
                )
                .into_any_element(),
        )
    }

    fn language_box(&self, busy: bool, cx: &mut Context<Self>) -> gpui::Div {
        // the names and the line under each are in their own language, whatever the window speaks
        const LANGS: [(&str, &str, &str); 3] = [
            ("en", "English", "App language only"),
            ("ru", "Русский", "Только язык приложения"),
            ("zh-CN", "简体中文", "仅更改程序界面语言"),
        ];
        div()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(10.))
            .child(
                div()
                    .size(px(62.))
                    .mb(px(16.))
                    .rounded(px(18.))
                    .bg(primary_dim())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(gpui::svg().path("logo.svg").size(px(34.)).text_color(primary())),
            )
            .child(div().font_family(HEAD).text_size(px(21.)).font_weight(FontWeight::EXTRA_BOLD).mb(px(6.)).child("Choose your language"))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(muted())
                    .mb(px(22.))
                    .text_center()
                    .child("Выберите язык · 可随时在设置中更改 · you can change this anytime in Settings"),
            )
            .child(div().w_full().flex().flex_col().gap(px(11.)).children(LANGS.iter().map(|&(code, name, only)| {
                let flag: String = code.chars().take(2).collect::<String>().to_uppercase();
                div()
                    .id(code)
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(16.))
                    .py(px(14.))
                    .rounded(px(RADIUS_SM))
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .when(busy, |d| d.opacity(0.5))
                    .when(!busy, |d| {
                        d.cursor_pointer()
                            .hover(|d| d.bg(primary_dim()).border_color(alpha(primary(), 0.4)))
                            .on_click(cx.listener(move |this, _, _, cx| this.pick_language(code, cx)))
                    })
                    .child(
                        div()
                            .size(px(40.))
                            .flex_none()
                            .rounded(px(11.))
                            .bg(primary_dim())
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(HEAD)
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(primary())
                            .child(flag),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).child(name))
                            .child(div().text_size(px(11.5)).text_color(muted()).child(only)),
                    )
                    .child(icon("chevron_right", 20.).text_color(muted()))
            })))
    }

    fn adult_box(&self, n: usize, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(head("18_up_rating", L!("Показывать моды 18+?"), L!("Спрашиваем один раз, ответ можно поменять в настройках")))
            .child(div().text_size(px(TEXT_SM)).line_height(gpui::relative(1.5)).child(L!(
                "В каталоге {0} для взрослых: откровенные модели героев. Пока ты не ответишь, их не видно ни в каталоге, ни в поиске.",
                mods_word(n)
            )))
            .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Уже установленные моды это не трогает.")))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(10.))
                    .child(btn("adultNo", Btn::Plain, Size::Md, None, L!("Не показывать")).on_click(cx.listener(|this, _, _, cx| this.answer_adult(Some(false), cx))))
                    .child(btn("adultYes", Btn::Primary, Size::Md, None, L!("Мне есть 18, показывать")).on_click(cx.listener(|this, _, _, cx| this.answer_adult(Some(true), cx)))),
            )
    }

    fn telemetry_box(&self, ping: Option<&str>, cx: &mut Context<Self>) -> gpui::Div {
        let col = |title: String, lines: Vec<String>| {
            div()
                .flex_1()
                .min_w(px(220.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .children(lines.into_iter().map(|l| {
                    div().flex().gap(px(6.)).text_size(px(TEXT_SM)).line_height(gpui::relative(1.45)).child("•").child(div().flex_1().min_w_0().child(l))
                }))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(head("monitoring", L!("Статистика и отчёты о падениях"), L!("Чтобы чинить то, что ломается у вас, а не только у нас.")))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(18.))
                    .child(col(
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
                        .font_family(MONO)
                        .text_size(px(TEXT_XS))
                        .child(p.to_string()),
                )
            })
            .child(div().flex().justify_end().child(btn("telemetryGo", Btn::Primary, Size::Md, None, L!("Продолжить")).on_click(cx.listener(|this, _, _, cx| this.telemetry_seen(cx)))))
    }

    fn support_box(&self, cx: &mut Context<Self>) -> gpui::Div {
        let open = self.support_open();
        let step = support_step;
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
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(head("favorite", L!("Нравится Mod Manager?"), L!("Две просьбы. Обе бесплатные и занимают минуту.")))
            .child(step(
                1,
                L!("Поставь звезду на GitHub"),
                star,
                L!("Звёзды видят разработчики. По ним они находят проект и приходят добавлять функции, чинить ошибки и улучшать приложение."),
            ))
            .child(step(
                2,
                L!("Расскажи о нас"),
                copy,
                L!("Пост на Reddit, сообщение в Discord, комментарий под видео про моды: так приложение находят новые люди."),
            ))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(10.))
                    .child(closing("supportLater", L!("Напомнить позже"), "later"))
                    .child(closing("supportDone", L!("Уже сделано"), "done")),
            )
    }
}

/// `.support-step`: its number, title and button on one line, and why under them.
pub fn support_step(n: u8, title: String, button: gpui::Stateful<gpui::Div>, desc: String) -> gpui::Div {
    div()
        .p(px(14.))
        .rounded(px(RADIUS_SM))
        .bg(bg_elev())
        .border_1()
        .border_color(border())
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .size(px(22.))
                        .flex_none()
                        .rounded_full()
                        .bg(alpha(primary(), 0.18))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(TEXT_XS))
                        .font_weight(FontWeight::BOLD)
                        .child(n.to_string()),
                )
                .child(div().flex_1().min_w_0().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(title))
                .child(button),
        )
        .child(div().pl(px(32.)).text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.5)).child(desc))
}

/// `.tool-head`: an icon, a title and the line under it.
fn head(ic: &'static str, title: String, sub: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(icon(ic, 30.).text_color(primary()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title))
                .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(sub)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_are_shown_after_an_update_and_not_on_a_first_start() {
        let answer = |unseen: bool, notes: &str| json!({ "version": "6.0.0", "notes": notes, "unseen": unseen });
        assert_eq!(unseen_notes(&answer(true, "- a")), Some(("6.0.0".into(), vec!["a".into()])));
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
