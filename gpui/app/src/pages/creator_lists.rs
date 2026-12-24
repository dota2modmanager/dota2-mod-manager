//! The author's mods in the catalog with the way to update one, and the upload history
//! (renderer/creator/MyMods.tsx, HistoryPanel.tsx; the rules are in creator_model.rs).

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

use super::creator_model::*;
use super::widgets::{btn, fchip, Btn, Size};
use crate::feel::Lit;
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.)
}

/// HistoryPanel.tsx STATE: the word and the icon of each state.
fn state_words(s: HistoryState) -> (String, &'static str, gpui::Rgba) {
    match s {
        HistoryState::Moderation => (L!("На модерации"), "hourglass_top", warning()),
        HistoryState::Accepted => (L!("Принято"), "check_circle", installed()),
        HistoryState::Rejected => (L!("Отклонено"), "cancel", danger()),
    }
}

fn when_words(iso: &str) -> String {
    match ago(iso, now_ms()) {
        None => String::new(),
        Some((_, AgoUnit::Now)) => L!("только что"),
        Some((n, AgoUnit::Min)) => L!("{0} мин назад", n),
        Some((n, AgoUnit::Hour)) => L!("{0} ч назад", n),
        Some((n, AgoUnit::Day)) => L!("{0} дн. назад", n),
        Some((n, AgoUnit::Month)) => L!("{0} мес. назад", n),
    }
}

impl Shell {
    /// MyMods: who the author is is in the head; here the toolbar and one row per mod.
    pub fn creator_my_mods(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.catalog.categories.is_empty() {
            return div().text_color(muted()).child(L!("Каталог ещё не загружен: открой «Каталог», и здесь появятся твои моды")).into_any_element();
        }
        if self.creator.author.trim().is_empty() {
            return div().text_color(muted()).child(L!("Выбери своё имя автора, чтобы увидеть свои моды")).into_any_element();
        }
        let list = self.creator_published();
        if list.is_empty() {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .py(px(30.))
                .child(icon("inventory_2", 40.).text_color(faint()))
                .child(div().font_weight(FontWeight::BOLD).child(L!("Модов в каталоге пока нет")))
                .child(div().text_size(px(12.5)).text_color(muted()).child(L!("Новый мод собирается на вкладке «Черновики»: после модерации он появится здесь.")))
                .child(btn("creatorPubNew", Btn::Primary, Size::Sm, Some("add"), L!("Новый мод")).on_click(cx.listener(|this, _, _, cx| {
                    this.creator.tab = super::creator::Tab::Drafts;
                    this.creator_new(cx);
                })))
                .into_any_element();
        }
        let query = self.creator.inputs.as_ref().map(|i| i.search.read(cx).text().to_string()).unwrap_or_default();
        let (category, by_name) = (self.creator.category.clone(), self.creator.sort_name);
        let shown = filter_published(&list, &query, &category, if by_name { Sort::Name } else { Sort::New });
        let cats = category_counts(&list);

        let mut tools = div().flex().flex_col().gap(px(10.)).mb(px(12.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .children(self.creator.inputs.clone().map(|i| {
                    div().flex_1().min_w_0().flex().items_center().gap(px(8.)).child(icon("search", 16.).text_color(faint())).child(super::creator::input_box(&i.search))
                }))
                .child(fchip("creatorSortNew", None, L!("Новые"), !by_name).on_click(cx.listener(|this, _, _, cx| {
                    this.creator.sort_name = false;
                    cx.notify();
                })))
                .child(fchip("creatorSortName", None, L!("По названию"), by_name).on_click(cx.listener(|this, _, _, cx| {
                    this.creator.sort_name = true;
                    cx.notify();
                }))),
        );
        if cats.len() > 1 {
            let mut row = div().flex().flex_wrap().gap(px(8.));
            let all = list.len();
            row = row.child(fchip("creatorCat-all", None, format!("{} {all}", L!("Все")), category.is_empty()).on_click(cx.listener(|this, _, _, cx| {
                this.creator.category.clear();
                cx.notify();
            })));
            for (id, label, n) in cats {
                let pick = id.clone();
                row = row.child(fchip(gpui::SharedString::from(format!("creatorCat-{id}")), None, format!("{label} {n}"), category == id).on_click(cx.listener(move |this, _, _, cx| {
                    this.creator.category = pick.clone();
                    cx.notify();
                })));
            }
            tools = tools.child(row);
        }

        let mut rows: Vec<AnyElement> = vec![];
        for (n, p) in shown.iter().enumerate() {
            let draft = self.creator.drafts.iter().any(|d| d.replaces.as_ref().is_some_and(|r| r.0 == p.category && same_mod(&r.1, &p.name)));
            let last = recent_submission(&self.creator.history, &p.name, now_ms(), 30.);
            let cover = self.cover_in(p.preview.as_deref(), 6., cx);
            let (cat, name) = (p.category.clone(), p.name.clone());
            let busy = self.creator.busy;
            let chip = last.as_ref().map(|l| {
                let st = state_of(l);
                let (word, ic, col) = state_words(st);
                let word = word.to_lowercase();
                let text = if l["kind"] == "update" { L!("Обновление: {0}", word) } else { word };
                div().flex().items_center().gap(px(4.)).text_size(px(11.5)).text_color(col).child(icon(ic, 13.)).child(text)
            });
            let why = last.as_ref().filter(|l| state_of(l) == HistoryState::Rejected).and_then(|l| l["reason"].as_str().filter(|s| !s.is_empty()).or(l["note"].as_str()).map(str::to_string));
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(10.))
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(border())
                    .bg(surface())
                    .child(div().w(px(96.)).h(px(54.)).flex_none().rounded(px(6.)).overflow_hidden().child(cover))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().font_weight(FontWeight::BOLD).truncate().child(p.name.clone()))
                            .child(div().flex().gap(px(10.)).text_size(px(11.5)).text_color(muted()).child(p.category_label.clone()).when(p.styles > 1, |r| r.child(L!("Стилей: {0}", p.styles))))
                            .children(chip)
                            .children(why.map(|w| div().text_size(px(11.5)).text_color(danger()).child(w))),
                    )
                    .child(
                        btn(gpui::SharedString::from(format!("creatorUpd-{n}")), Btn::Primary, Size::Sm, Some(if draft { "edit_note" } else { "upgrade" }), if draft { L!("Продолжить обновление") } else { L!("Обновить") })
                            .when(busy, |b| b.opacity(0.5))
                            .when(!busy, |b| b.on_click(cx.listener(move |this, _, _, cx| this.creator_start_update(cat.clone(), name.clone(), cx)))),
                    )
                    .into_any_element(),
            );
        }
        let body = if rows.is_empty() {
            div().flex().items_center().gap(px(8.)).text_color(muted()).child(icon("search_off", 18.)).child(L!("Ничего не нашлось")).into_any_element()
        } else {
            div().flex().flex_col().gap(px(8.)).children(rows).into_any_element()
        };
        div().flex().flex_col().child(tools).child(body).into_any_element()
    }

    /// HistoryPanel: the tally that is also the filter, then each submission, newest first.
    pub fn creator_history_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let items = self.creator.history.clone();
        let filter = self.creator.history_filter.min(3);
        let counts = count_states(&items);
        let shown: Vec<_> = newest_first(&items)
            .into_iter()
            .filter(|it| match filter {
                1 => state_of(it) == HistoryState::Moderation,
                2 => state_of(it) == HistoryState::Accepted,
                3 => state_of(it) == HistoryState::Rejected,
                _ => true,
            })
            .collect();
        let tiles = [(0, L!("Всего")), (1, L!("На модерации")), (2, L!("Принято")), (3, L!("Отклонено"))];
        let mut tally = div().flex().gap(px(8.)).mb(px(10.));
        for (f, label) in tiles {
            tally = tally.child(fchip(format!("creatorHist-{f}"), None, format!("{label} {}", counts[f]), filter == f).on_click(cx.listener(move |this, _, _, cx| {
                this.creator.history_filter = f;
                cx.notify();
            })));
        }
        let decided = counts[2] + counts[3];
        let mut list = div().flex().flex_col().gap(px(8.));
        for (n, it) in shown.iter().enumerate() {
            let st = state_of(it);
            let (word, ic, col) = state_words(st);
            let name = it["name"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| L!("Без имени"));
            let url = it["url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(str::to_string);
            let why = it["reason"].as_str().filter(|s| !s.is_empty()).or(it["note"].as_str().filter(|s| !s.is_empty())).map(str::to_string);
            let when = it["createdAt"].as_str().map(when_words).unwrap_or_default();
            let linked = url.clone();
            list = list.child(
                div()
                    .id(gpui::SharedString::from(format!("creatorHistItem-{n}")))
                    .flex()
                    .gap(px(10.))
                    .p(px(10.))
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(alpha(col, 0.35))
                    .bg(surface())
                    .when(url.is_some(), |d| d.cursor_pointer().lit(surface_hover(), None))
                    .when_some(linked, |d, u| d.on_click(cx.listener(move |this, _, _, cx| this.open_external(&u, cx))))
                    .child(icon(ic, 20.).text_color(col).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().font_weight(FontWeight::BOLD).truncate().child(name))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(10.))
                                    .text_size(px(11.5))
                                    .text_color(muted())
                                    .when(it["kind"] == "update", |r| r.child(L!("Обновление")))
                                    .child(when),
                            )
                            .when(st == HistoryState::Rejected && why.is_some(), |c| {
                                c.child(div().flex().gap(px(6.)).text_size(px(12.)).child(icon("forum", 14.).flex_none()).child(div().flex_1().min_w_0().child(why.unwrap_or_default())))
                            }),
                    )
                    .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(col).child(word)),
            );
        }
        let body = if !self.creator.history_error.is_empty() {
            div().text_color(danger()).child(format!("{}: {}", L!("Не удалось загрузить историю"), self.creator.history_error)).into_any_element()
        } else if self.creator.history_loading && items.is_empty() {
            div().text_color(muted()).child(L!("Загрузка…")).into_any_element()
        } else if items.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .py(px(24.))
                .child(icon("rocket_launch", 36.).text_color(faint()))
                .child(div().font_weight(FontWeight::BOLD).child(L!("Загрузок еще нет")))
                .child(div().text_size(px(12.5)).text_color(muted()).child(L!("Отправленные моды появятся здесь: на модерации, принятые и отклонённые с причиной.")))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .child(tally)
                .when(decided > 0, |c| c.child(div().mb(px(10.)).text_size(px(12.)).text_color(muted()).child(L!("Принято {0} из {1} рассмотренных", counts[2], decided))))
                .child(if shown.is_empty() { div().text_color(muted()).child(L!("Здесь пусто")).into_any_element() } else { list.into_any_element() })
                .into_any_element()
        };
        let loading = self.creator.history_loading;
        crate::toast_tray::covering()
            .id("creatorHistoryScrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x030306cc))
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.creator.history_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("creatorHistory")
                    .w(px(640.))
                    .max_h(px(620.))
                    .flex()
                    .flex_col()
                    .p(px(22.))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(win_edge())
                    .rounded(px(RADIUS_LG)).shadow(win_light())
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .mb(px(12.))
                            .child(div().flex_1().min_w_0().flex().items_center().gap(px(8.)).font_family(HEAD).text_size(px(16.)).font_weight(FontWeight::BOLD).child(icon("history", 18.)).child(L!("История загрузок")))
                            .child(
                                btn("creatorHistoryRefresh", Btn::Ghost, Size::Sm, Some("refresh"), L!("Обновить историю"))
                                    .when(loading, |b| b.opacity(0.5))
                                    .when(!loading, |b| b.on_click(cx.listener(|this, _, _, cx| this.creator_history(false, cx)))),
                            )
                            .child(btn("creatorHistoryClose", Btn::Ghost, Size::Sm, Some("close"), L!("Закрыть")).on_click(cx.listener(|this, _, _, cx| {
                                this.creator.history_open = false;
                                cx.notify();
                            }))),
                    )
                    .child(div().id("creatorHistoryBody").flex_1().min_w_0().min_h_0().overflow_y_scroll().child(body)),
            )
            .into_any_element()
    }
}
