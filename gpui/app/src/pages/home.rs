//! Home: where the window opens, and where the name in the title bar leads (renderer/home/,
//! views/home.ts, styles/home.css). The name and the version, a way into every section with what
//! is in it now, the catalog's newest mods, then this version's changes beside the game's state.

use gpui::{div, prelude::*, px, svg, Context, Div, FontWeight, SharedString, Window};
use serde_json::{json, Value};

use crate::motion::Enters;
use crate::chrome::new_dot;
use crate::i18n::{lang, Lang};
use crate::icons::icon;
use crate::theme::*;
use crate::{Page, Shell, L};

/// home/model.ts NOTES_SHOWN, NEWS_SHOWN, RECENT_SHOWN
const NOTES_SHOWN: usize = 5;
const NEWS_SHOWN: usize = 3;
const RECENT_SHOWN: usize = 6;

#[derive(Default)]
pub struct HomeData {
    pub version: String,
    pub notes: Vec<String>,
    pub notes_raw: String,
    pub stars: Option<u64>,
    pub patch: Value,
    pub notices: Vec<Value>,
}

/// home/model.ts latestNews: newest first, those without a date after those with one.
pub fn latest_news(notices: &[Value]) -> Vec<Value> {
    let mut out = notices.to_vec();
    out.sort_by(|a, b| b["date"].as_str().unwrap_or("").cmp(a["date"].as_str().unwrap_or("")));
    out.truncate(NEWS_SHOWN);
    out
}

/// A changelog's line without its markdown.
fn plain(s: &str) -> String {
    // a link keeps its words
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        match rest[open..].find("](").and_then(|m| rest[open + m..].find(')').map(|c| (m, c))) {
            Some((mid, close)) => {
                out.push_str(&rest[..open]);
                out.push_str(&rest[open + 1..open + mid]);
                rest = &rest[open + mid + close + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect::<String>().trim().to_string()
}

/// Everything the changelog lists, for the "What's new" window: each item whole, the lines it was
/// wrapped into joined again. Its headings alone ("Fixed", "New") say nothing there.
pub fn full_notes(section: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let mut open = false;
    for line in section.lines() {
        if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            items.push(item.trim().to_string());
            open = true;
        } else if open && line.starts_with(' ') && !line.trim().is_empty() {
            if let Some(item) = items.last_mut() {
                item.push(' ');
                item.push_str(line.trim());
            }
        } else {
            open = false;
        }
    }
    if items.is_empty() {
        return section.lines().filter_map(|l| l.strip_prefix("### ")).map(plain).collect();
    }
    items.iter().map(|i| plain(i)).collect()
}

/// A version's changes on the home page, each its first sentence. What stands above the first
/// heading is about the update itself, so with headings only the lists under them count; a
/// section with no list gives its headings.
pub fn note_points(section: &str) -> Vec<String> {
    let changes = section.find("### ").map_or(section, |at| &section[at..]);
    let mut seen: Vec<String> = Vec::new();
    for point in full_notes(changes) {
        let end = point.match_indices(". ").next().map_or(point.len(), |(at, _)| at);
        let first = point[..end].trim_end_matches('.').to_string();
        if !first.is_empty() && !seen.contains(&first) {
            seen.push(first);
        }
    }
    seen.truncate(NOTES_SHOWN);
    seen
}

/// home/model.ts shortCount: 1 234, and 12.3k past ten thousand
fn short_count(n: u64) -> String {
    if n >= 10_000 {
        let k = n as f64 / 1000.;
        let s = if n >= 100_000 { format!("{k:.0}") } else { format!("{k:.1}") };
        return format!("{}k", s.trim_end_matches(".0"));
    }
    crate::i18n::number(n as i64).replace(',', "\u{a0}")
}

/// `.btn.btn-ghost.btn-sm`
pub fn ghost_button(id: impl Into<gpui::ElementId>, ic: Option<(&str, Option<gpui::Rgba>)>, label: impl Into<SharedString>) -> gpui::Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(7.))
        .px(px(13.))
        .py(px(6.))
        .rounded_full()
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(muted())
        .cursor_pointer()
        .hover(|s| s.bg(surface()).text_color(text()))
        .children(ic.map(|(i, c)| icon(i, 16.).when_some(c, |d, c| d.text_color(c))))
        .child(label.into())
}

/// `.home-panel`
fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_3()
        .py_4()
        .px(px(24.))
        .border_1()
        .border_color(border())
        .rounded(px(RADIUS_MD))
        .bg(surface())
}

fn panel_title(t: String) -> Div {
    div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(t)
}

/// `.section-h`: an icon, the heading, a hairline, and a way into the rest after it
pub fn section_h(ic: &str, title: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .mt_1()
        .mb(px(13.))
        .font_family(HEAD)
        .text_size(px(16.))
        .font_weight(FontWeight::BOLD)
        .child(icon(ic, 19.).text_color(primary()))
        .child(title)
        .child(div().flex_1().h(px(1.)).bg(border()))
}

impl Shell {
    /// What Home reads besides the catalog and the library: the version and its notes, the stars,
    /// the state of the game's patch.
    pub fn load_home(&mut self, cx: &mut Context<Self>) {
        self.call("app:version", vec![], cx, |this, r, _| {
            this.home.version = r.ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        });
        let code = match lang() {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::Zh => "zh-CN",
        };
        self.call("app:notes", vec![json!(code)], cx, |this, r, _| {
            let raw = r.ok().and_then(|v| v["notes"].as_str().map(str::to_string)).unwrap_or_default();
            this.home.notes = note_points(&raw);
            this.home.notes_raw = raw;
        });
        self.call("patch:state", vec![], cx, |this, r, _| {
            this.home.patch = r.unwrap_or(Value::Null);
        });
        self.call("config:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                let list = v["notices"].as_array().cloned().unwrap_or_default();
                this.home.notices = latest_news(&list);
                this.news_said(&v);
            }
        });
        if self.home.stars.is_none() {
            self.call("app:stars", vec![], cx, |this, r, _| {
                this.home.stars = r.ok().and_then(|v| v.as_u64().or_else(|| v["stars"].as_u64()));
            });
        }
        if self.presets.is_empty() {
            self.load_presets(cx);
        }
    }

    pub fn home_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width.to_f64() as f32;
        // core/installed.ts cosmeticPicks: the builder's items that are on
        let picks = self.installed.iter().filter(|m| m.category_id == "cosmetic" && m.enabled).count();
        let installed = self.installed.len();
        let on = self.installed.iter().filter(|m| m.enabled).count();
        let dests: Vec<(&'static str, &'static str, String, String, bool, Page)> = vec![
            (
                "catalog",
                "grid_view",
                L!("Каталог"),
                if self.catalog.total > 0 { L!("{0} модов от сообщества", short_count(self.catalog.total as u64)) } else { L!("Моды от сообщества") },
                false,
                Page::Catalog,
            ),
            (
                "items",
                "checkroom",
                L!("Предметы"),
                if picks > 0 { L!("Конструктор героев, надето: {0}", picks) } else { L!("Конструктор героев и виды из игры") },
                false,
                Page::Items,
            ),
            ("studio", "construction", L!("Мастерская"), L!("Инструменты из файлов игры"), self.studio_new, Page::Workshop),
            (
                "library",
                "inventory_2",
                L!("Мои моды"),
                if installed > 0 { L!("Стоит {0}, включено {1}", installed, on) } else { L!("Пока ничего не стоит") },
                false,
                Page::MyMods,
            ),
            (
                "presets",
                "bookmarks",
                L!("Пресеты"),
                if self.presets.is_empty() { L!("Готовые наборы и свои") } else { L!("Сохранено: {0}", self.presets.len()) },
                false,
                Page::Presets,
            ),
            (
                "profile",
                "account_circle",
                L!("Профиль"),
                self.account.as_ref().and_then(|a| a.name.clone()).unwrap_or_else(|| L!("Статистика и аккаунт")),
                false,
                Page::Profile,
            ),
        ];
        // the ways in: one row while the window has room, two rows of three under it
        let content_w = width - 52.;
        let dest_cols = ((content_w + 12.) / (190. + 12.)).floor().clamp(1., 6.) as u16;
        let recent_cols: u16 = if width < 1180. { 3 } else { 6 };
        let adult = self.settings.show_adult;
        let recent: Vec<_> = self.catalog.recent.iter().filter(|m| adult || !m.adult()).take(RECENT_SHOWN).cloned().collect();
        let cards: Vec<_> = recent.iter().enumerate().map(|(i, m)| self.mod_card(("home-recent", i), m, true, cx).enters(self.cards_in(), i)).collect();
        let status = self.home_status(cx);
        let version = self.home.version.clone();

        div()
            .id("home")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .pt(px(22.))
                    .px(px(26.))
                    .pb(px(90.))
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    // the name, the version, the links
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(svg().path("logo.svg").size(px(28.)).text_color(primary()))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap_3()
                                    .child(
                                        div()
                                            .font_family(HEAD)
                                            .text_size(px(TEXT_XL))
                                            .font_weight(FontWeight::BOLD)
                                            .child("Dota 2 Mod Manager"),
                                    )
                                    .when(!version.is_empty(), |d| {
                                        d.child(div().text_size(px(TEXT_SM)).text_color(faint()).child(L!("Версия {0}", version)))
                                    }),
                            )
                            .child(
                                div()
                                    .ml_auto()
                                    .flex()
                                    .gap_1()
                                    .child(
                                        ghost_button(
                                            "homeStars",
                                            Some(("star", Some(warning()))),
                                            self.home.stars.map_or("GitHub".to_string(), |n| L!("{0} на GitHub", short_count(n))),
                                        )
                                        .on_click(|_, _, _| {
                                            let _ = crate::backend::open_with_system("https://github.com/dota2modmanager/dota2-mod-manager");
                                        }),
                                    )
                                    .child(ghost_button("homeDiscord", Some(("forum", None)), "Discord").on_click(cx.listener(|this, _, _, _| {
                                        let url = this.catalog.news_url("discord.").unwrap_or_else(|| "https://discord.gg/PBvG8D9MxT".into());
                                        let _ = crate::backend::open_with_system(&url);
                                    })))
                                    .child(ghost_button("homeSite", Some(("language", None)), L!("Сайт")).on_click(|_, _, _| {
                                        let ru = lang() == Lang::Ru;
                                        let _ = crate::backend::open_with_system(if ru { "https://dota2modmanager.com/ru/" } else { "https://dota2modmanager.com/" });
                                    })),
                            ),
                    )
                    // the ways into the sections
                    .child(div().grid().grid_cols(dest_cols).gap_3().children(dests.into_iter().map(
                        |(id, ic, title, line, fresh, page)| {
                            div()
                                .id(id)
                                .flex()
                                .items_start()
                                .gap_3()
                                .p_4()
                                .border_1()
                                .border_color(border())
                                .rounded(px(RADIUS_MD))
                                .bg(surface())
                                .cursor_pointer()
                                .hover(|s| s.bg(surface_hover()).border_color(border_strong()))
                                .active(|s| s.bg(state_active()))
                                .child(icon(ic, 24.).text_color(primary()))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .font_family(HEAD)
                                                .text_size(px(TEXT_MD))
                                                .font_weight(FontWeight::BOLD)
                                                .child(title)
                                                .when(fresh, |d| d.child(new_dot())),
                                        )
                                        .child(div().text_size(px(TEXT_SM)).line_height(px(19.5)).text_color(muted()).child(line)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
                        },
                    )))
                    // the catalog's newest
                    .when(!cards.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    section_h("new_releases", L!("Новое в каталоге")).child(
                                        ghost_button("homeRecentAll", None, L!("Все новые")).on_click(cx.listener(|this, _, _, cx| {
                                            this.category = None;
                                            this.cat.all_recent = true;
                                            this.go(Page::Catalog, cx);
                                        })),
                                    ),
                                )
                                .child(div().grid().grid_cols(recent_cols).gap(px(14.)).children(cards)),
                        )
                    })
                    // what this version changed, and the state of things
                    .child(
                        div()
                            .grid()
                            .grid_cols(if content_w >= 2. * 340. + 12. { 2 } else { 1 })
                            .gap_3()
                            .items_start()
                            .child(
                                panel()
                                    .child(panel_title(if version.is_empty() { L!("Что нового") } else { L!("Что нового в {0}", version) }))
                                    .map(|d| {
                                        if self.home.notes.is_empty() {
                                            d.child(
                                                div()
                                                    .text_size(px(TEXT_SM))
                                                    .text_color(muted())
                                                    .child(L!("Список изменений этой версии появится с релизом.")),
                                            )
                                        } else {
                                            d.child(div().flex().flex_col().gap_2().w_full().text_size(px(TEXT_SM)).children(
                                                self.home.notes.iter().map(|n| {
                                                    div()
                                                        .flex()
                                                        .gap_2()
                                                        .child(div().mt(px(8.)).ml_1().size(px(5.)).flex_none().rounded_full().bg(primary()))
                                                        .child(div().flex_1().min_w_0().child(n.clone()))
                                                }),
                                            ))
                                        }
                                    })
                                    .child(ghost_button("homeNotesAll", None, L!("Все изменения")).on_click(cx.listener(|this, _, window, cx| {
                                        let points = full_notes(&this.home.notes_raw);
                                        if points.is_empty() {
                                            let _ = crate::backend::open_with_system("https://github.com/dota2modmanager/dota2-mod-manager/releases");
                                            return;
                                        }
                                        let title = if this.home.version.is_empty() {
                                            L!("Что нового")
                                        } else {
                                            L!("Что нового в {0}", this.home.version)
                                        };
                                        let body = crate::dialog::Body::Check {
                                            icon: "new_releases",
                                            title,
                                            sub: String::new(),
                                            lines: points.into_iter().map(|p| (crate::dialog::Level::Ok, p)).collect(),
                                            advice: String::new(),
                                        };
                                        let dlg = crate::dialog::Dialog::check(body, L!("Закрыть")).with_extra(
                                            "GitHub".into(),
                                            "open_in_new",
                                            |_, _| {
                                                let _ = crate::backend::open_with_system("https://github.com/dota2modmanager/dota2-mod-manager/releases");
                                            },
                                        );
                                        this.open_dialog(dlg, window, cx);
                                    }))),
                            )
                            .child(
                                panel()
                                    .child(panel_title(L!("Сейчас")))
                                    .child(status)
                                    .when(!self.home.notices.is_empty(), |d| {
                                        let rows: Vec<_> = self
                                            .home
                                            .notices
                                            .iter()
                                            .enumerate()
                                            .map(|(i, n)| {
                                                let date = n["date"].as_str().unwrap_or("").to_string();
                                                let text_s = n["text"].as_str().unwrap_or("").to_string();
                                                let url = n["url"].as_str().filter(|u| !u.is_empty()).map(str::to_string);
                                                let warn = n["level"].as_str() == Some("warn");
                                                div()
                                                    .flex()
                                                    .flex_wrap()
                                                    .items_baseline()
                                                    .gap_2()
                                                    .text_size(px(TEXT_SM))
                                                    .text_color(if warn { warning() } else { text() })
                                                    .when(!date.is_empty(), |d| d.child(div().text_size(px(TEXT_XS)).text_color(faint()).child(date)))
                                                    .child(text_s)
                                                    .when_some(url, |d, u| {
                                                        d.child(ghost_button(("homeNews", i), None, L!("Подробнее")).on_click(move |_, _, _| {
                                                            let _ = crate::backend::open_with_system(&u);
                                                        }))
                                                    })
                                            })
                                            .collect();
                                        d.child(div().mt_2().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(L!("Новости")))
                                            .child(div().flex().flex_col().gap_2().w_full().children(rows))
                                    }),
                            ),
                    ),
            )
    }

    /// views/home.ts status: what about the game needs the user now, or one line that all works.
    fn home_status(&self, cx: &mut Context<Self>) -> Div {
        let mut rows: Vec<(&str, String, bool, Option<gpui::AnyElement>)> = vec![];
        let valid = self.dota_path.is_some();
        if !valid {
            let btn = ghost_button("homePickPath", None, L!("Указать путь"))
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx)))
                .into_any_element();
            rows.push(("folder_off", L!("Dota 2 не найдена: моды некуда ставить"), false, Some(btn)));
        }
        if self.master_off {
            rows.push(("toggle_off", L!("Все моды выключены переключателем «Моды» внизу"), false, None));
        }
        let st = &self.home.patch;
        let table_off = if self.settings.schema_patch || self.master_off {
            0
        } else {
            st["mods"].as_u64().unwrap_or(0) + st["cosmeticsPicked"].as_u64().unwrap_or(0)
        };
        if table_off > 0 {
            let btn = ghost_button("homeEnableTable", None, L!("Включить"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.call("patch:setEnabled", vec![json!(true)], cx, |this, r, cx| match r {
                        Ok(_) => {
                            this.load_settings(cx);
                            this.load_home(cx);
                        }
                        Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
                    });
                }))
                .into_any_element();
            rows.push(("table_view", L!("Виды из игры и эффекты модов ждут таблицу предметов: {0}", table_off), false, Some(btn)));
        }
        let truthy = |k: &str| st[k].as_bool() == Some(true);
        if self.settings.schema_patch && !self.master_off && !st.is_null() && (truthy("stale") || !truthy("patched") || (truthy("signable") && !truthy("signed"))) {
            rows.push(("build", L!("Обновление Dota стёрло правку в файлах игры. Она вернётся при запуске кнопкой «Играть»"), false, None));
        }
        if rows.is_empty() && valid {
            rows.push(("check_circle", L!("Всё работает: Dota найдена, моды на месте"), true, None));
        }
        div().flex().flex_col().gap_2().w_full().text_size(px(TEXT_SM)).children(rows.into_iter().map(|(ic, t, ok, act)| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(ic, 20.).text_color(if ok { installed() } else { warning() }))
                .child(div().flex_1().min_w_0().child(t))
                .children(act)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changelog_section_reads_as_its_items_and_without_them_as_its_headings() {
        assert_eq!(note_points("### One [link](http://x)\ntext\n### Two\n### One [link](http://y)"), vec!["One link", "Two"]);
        let section = "We moved.\n\n- On Mac do this.\n\n### New\n\n- **Shuffle.** Pick\n  looks.\n- Two\n\n### Fixed\n\n- Three in 6.0.0. Four";
        assert_eq!(note_points(section), vec!["Shuffle", "Two", "Three in 6.0.0"]);
        assert_eq!(note_points("- a *b*\n- c"), vec!["a b", "c"]);
        let wrapped = "### Fixed\n\n- **One** and\n  its [end](http://x).\n- Two\n\nwords\n\n### New\n- Three";
        assert_eq!(full_notes(wrapped), vec!["One and its end.", "Two", "Three"]);
        assert_eq!(full_notes("### One\ntext"), vec!["One"]);
    }
}
