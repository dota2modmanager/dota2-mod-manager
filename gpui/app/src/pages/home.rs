//! Home: where the window opens, and where the name in the title bar leads (renderer/home/,
//! views/home.ts, styles/home.css). The name and the version, a way into every section with what
//! is in it now, the catalog's newest mods, then this version's changes beside the game's state.

use gpui::{div, prelude::*, px, svg, Context, Div, FontWeight, SharedString, Window};
use serde_json::{json, Value};

use crate::feel::Lit;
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
pub(super) fn plain(s: &str) -> String {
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
    // `_` marks slanted words only at a word's edge: dota_english keeps its own
    let chars: Vec<char> = out.chars().collect();
    let in_word = |ix: usize| {
        let letter = |at: Option<usize>| at.and_then(|at| chars.get(at)).is_some_and(|c| c.is_alphanumeric());
        letter(ix.checked_sub(1)) && letter(Some(ix + 1))
    };
    let kept = chars.iter().enumerate().filter(|(ix, c)| !matches!(c, '*' | '`') && (**c != '_' || in_word(*ix)));
    kept.map(|(_, c)| c).collect::<String>().trim().to_string()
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
        .hover(|s| s.text_color(text())).lit(surface(), None)
        .children(ic.map(|(i, c)| icon(i, 16.).when_some(c, |d, c| d.text_color(c))))
        .child(label.into())
}

/// A way out of the app, in the colour of where it leads: rimmed and lit from the left, and glowing
/// under the pointer.
fn way_out(id: &'static str, ic: &'static str, colour: gpui::Rgba, label: String) -> gpui::Stateful<Div> {
    let hot = crate::feel::hot(id);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .pl(px(5.))
        .pr(px(15.))
        .rounded_full()
        .border_1()
        .border_color(alpha(colour, 0.42 + 0.5 * hot))
        .bg(gpui::linear_gradient(100., gpui::linear_color_stop(alpha(colour, 0.24 + 0.14 * hot), 0.), gpui::linear_color_stop(alpha(colour, 0.05 + 0.1 * hot), 1.)))
        .when(hot > 0., |d| d.shadow(vec![shadow_of(alpha(colour, 0.4 * hot), 0., 0., 16.)]))
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(text())
        .cursor_pointer()
        .child(
            div()
                .size(px(24.))
                .flex_none()
                .rounded_full()
                .bg(colour)
                .flex()
                .items_center()
                .justify_center()
                .child(crate::icons::icon_filled(ic, 16.).text_color(if luma(colour) > 0.5 { gpui::rgb(0x17181d) } else { gpui::rgb(0xffffff) })),
        )
        .child(label)
}

fn luma(c: gpui::Rgba) -> f32 {
    0.299 * c.r + 0.587 * c.g + 0.114 * c.b
}

/// How the page shares out the window: it never scrolls, so what is under has what is left.
struct Fit {
    /// a low or a narrow window: the ways in lose their second line
    tight: bool,
    gap: f32,
    head: f32,
    dest: f32,
    /// the two panels at the foot; None when not even their titles would fit
    panels: Option<f32>,
}

impl Fit {
    /// `room` and `content` are the page's height and the width inside its margins; `cards`, whether
    /// the catalog's newest are there.
    fn of(room: f32, content: f32, cards: bool) -> Fit {
        let tight = room < 740. || content < 1240.;
        let (gap, head, dest) = if tight { (14., 100., 50.) } else { (20., 126., 100.) };
        // a mod's card is its picture, sixteen by ten, and its words: a narrow one's name takes two lines
        let card = (content - 5. * CARD_GAP) / 6. * 0.625 + if tight { 92. } else { 68. };
        let newest = if cards { HEADING + card + gap } else { 0. };
        let left = room - 2. * gap - head - gap - dest - gap - newest;
        Fit { tight, gap, head, dest, panels: (left >= 90.).then(|| left.min(250.)) }
    }

    /// How many lines of the changes stand in a panel.
    fn notes(&self) -> usize {
        self.panels.map_or(0, |h| ((h - 66.) / 27.).max(0.) as usize)
    }
}

/// Between two cards, and the heading over them with what is under it.
const CARD_GAP: f32 = 14.;
const HEADING: f32 = 48.;

/// `.home-panel`
fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_3()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .py_4()
        .px(px(24.))
        .border_1()
        .border_color(border())
        .rounded(px(RADIUS_MD))
        .bg(surface())
}

fn panel_title(t: String) -> Div {
    div().flex_none().h(px(28.)).flex().items_center().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(t)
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
        let installed = self.records_shown();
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
        let content_w = width - 52.;
        let adult = self.settings.show_adult;
        let recent: Vec<_> = self.catalog.recent.iter().filter(|m| adult || !m.adult()).take(RECENT_SHOWN).cloned().collect();
        let mut cards: Vec<_> = recent.iter().enumerate().map(|(i, m)| self.mod_card(("home-recent", i), m, true, cx).enters(self.cards_in(), i)).collect();
        let (status, trouble) = self.home_status(cx);
        let version = self.home.version.clone();
        let room = window.viewport_size().height.to_f64() as f32 - crate::panels::top_h() - crate::panels::bottom_h();
        let mut fit = Fit::of(room, content_w, !cards.is_empty());
        // a window too low for both keeps the newest mods, unless something needs the user
        let trouble = trouble || self.home.notices.iter().any(|n| n["level"].as_str() == Some("warn"));
        if fit.panels.is_none() && trouble {
            cards.clear();
            fit = Fit::of(room, content_w, false);
        }
        let felt = |key: &'static str| {
            cx.listener(move |_: &mut Self, over: &bool, _: &mut Window, cx: &mut Context<Self>| {
                crate::feel::over(key, *over);
                cx.notify();
            })
        };

        div()
            .id("home")
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .child(
                div()
                    .pt(px(fit.gap))
                    .px(px(26.))
                    .flex()
                    .flex_col()
                    .gap(px(fit.gap))
                    // the name and the links, the version large behind them (release_notes.rs `head`)
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .h(px(fit.head))
                            .overflow_hidden()
                            .rounded(px(RADIUS_MD))
                            .border_1()
                            .border_color(alpha(primary(), 0.22))
                            .bg(gpui::linear_gradient(100., gpui::linear_color_stop(alpha(primary(), 0.24), 0.), gpui::linear_color_stop(alpha(accent(), 0.04), 1.)))
                            .when(!version.is_empty(), |d| {
                                d.child(
                                    div()
                                        .id("homeVersion")
                                        .absolute()
                                        .right(px(22.))
                                        .top(px(fit.head * -0.3))
                                        .font_family(HEAD)
                                        .font_weight(FontWeight::EXTRA_BOLD)
                                        .text_size(px(fit.head * 1.4))
                                        .line_height(gpui::relative(1.2))
                                        .text_color(alpha(primary(), 0.13 + 0.12 * crate::feel::hot("homeVersion")))
                                        .cursor_pointer()
                                        .on_hover(felt("homeVersion"))
                                        .on_click(cx.listener(|this, _, window, cx| this.home_notes(window, cx)))
                                        .child(version.clone()),
                                )
                            })
                            .child(
                                div()
                                    .absolute()
                                    .left(px(if fit.tight { 20. } else { 26. }))
                                    .top_0()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .items_start()
                                    .gap(px(if fit.tight { 8. } else { 12. }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(12.))
                                            .child(svg().path("logo.svg").size(px(if fit.tight { 28. } else { 34. })).text_color(primary()))
                                            .child(
                                                div()
                                                    .font_family(HEAD)
                                                    .text_size(px(if fit.tight { TEXT_XL } else { 34. }))
                                                    .line_height(gpui::relative(1.2))
                                                    .font_weight(FontWeight::EXTRA_BOLD)
                                                    .child("Dota 2 Mod Manager"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.))
                                            .child(
                                                way_out(
                                                    "homeStars",
                                                    "star",
                                                    gpui::rgb(0xffc64a),
                                                    self.home.stars.map_or("GitHub".to_string(), |n| L!("{0} на GitHub", short_count(n))),
                                                )
                                                .on_hover(felt("homeStars"))
                                                .on_click(|_, _, _| {
                                                    let _ = crate::backend::open_with_system("https://github.com/dota2modmanager/dota2-mod-manager");
                                                }),
                                            )
                                            .child(way_out("homeDiscord", "forum", gpui::rgb(0x5865f2), "Discord".into()).on_hover(felt("homeDiscord")).on_click(cx.listener(|this, _, _, _| {
                                                let url = this.catalog.news_url("discord.").unwrap_or_else(|| "https://discord.gg/PBvG8D9MxT".into());
                                                let _ = crate::backend::open_with_system(&url);
                                            })))
                                            .child(way_out("homeSite", "language", gpui::rgb(0x1fa98a), L!("Сайт")).on_hover(felt("homeSite")).on_click(|_, _, _| {
                                                let ru = lang() == Lang::Ru;
                                                let _ = crate::backend::open_with_system(if ru { "https://dota2modmanager.com/ru/" } else { "https://dota2modmanager.com/" });
                                            })),
                                    ),
                            ),
                    )
                    // the ways into the sections
                    .child(div().flex_none().h(px(fit.dest)).grid().grid_cols(6).gap(px(if fit.tight { 8. } else { 12. })).children(dests.into_iter().map(
                        |(id, ic, title, line, fresh, page)| {
                            div()
                                .id(id)
                                .flex()
                                .h(px(fit.dest))
                                .overflow_hidden()
                                .map(|d| if fit.tight { d.items_center().gap_2().px(px(12.)) } else { d.items_start().gap_3().p_4() })
                                .border_1()
                                .border_color(border())
                                .rounded(px(RADIUS_MD))
                                .bg(surface())
                                .cursor_pointer()
                                .lit(surface_hover(), Some(border_strong()))
                                .active(|s| s.bg(state_active()))
                                .child(icon(ic, if fit.tight { 20. } else { 24. }).flex_none().text_color(primary()))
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
                                                .text_size(px(if fit.tight { TEXT_BASE } else { TEXT_MD }))
                                                .whitespace_nowrap()
                                                .font_weight(FontWeight::BOLD)
                                                .child(title)
                                                .when(fresh, |d| d.child(new_dot())),
                                        )
                                        .when(!fit.tight, |d| d.child(div().text_size(px(TEXT_SM)).line_height(px(19.5)).text_color(muted()).child(line))),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
                        },
                    )))
                    // the catalog's newest
                    .when(!cards.is_empty(), |d| {
                        d.child(
                            div()
                                .flex_none()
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
                                .child(div().grid().grid_cols(6).gap(px(CARD_GAP)).children(cards)),
                        )
                    })
                    // what this version changed, and the state of things
                    .when_some(fit.panels, |d, tall| d.child(
                        div()
                            .flex_none()
                            .h(px(tall))
                            .grid()
                            .grid_cols(2)
                            .gap_3()
                            .child(
                                panel()
                                    .child(
                                        div()
                                            .flex_none()
                                            .h(px(28.))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(panel_title(if version.is_empty() { L!("Что нового") } else { L!("Что нового в {0}", version) }))
                                            .child(ghost_button("homeNotesAll", None, L!("Все изменения")).mr(px(-12.)).on_click(cx.listener(|this, _, window, cx| this.home_notes(window, cx)))),
                                    )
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
                                                self.home.notes.iter().take(fit.notes()).map(|n| {
                                                    div()
                                                        .flex()
                                                        .gap_2()
                                                        .child(div().mt(px(8.)).ml_1().size(px(5.)).flex_none().rounded_full().bg(primary()))
                                                        .child(div().flex_1().min_w_0().truncate().child(n.clone()))
                                                }),
                                            ))
                                        }
                                    })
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
                    )),
            )
    }

    /// Every change of this version, or the releases' page when the notes are not there.
    fn home_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if full_notes(&self.home.notes_raw).is_empty() {
            let _ = crate::backend::open_with_system("https://github.com/dota2modmanager/dota2-mod-manager/releases");
            return;
        }
        let dlg = super::notes_dialog(self.home.version.clone(), &self.home.notes_raw);
        self.open_dialog(dlg, window, cx);
    }

    /// views/home.ts status: what about the game needs the user now, or one line that all works.
    fn home_status(&self, cx: &mut Context<Self>) -> (Div, bool) {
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
            let mods = self.installed.iter().filter(|m| m.category_id != "tools" && !m.behind_looks);
            let (on, all) = mods.fold((0, 0), |(on, all), m| (on + usize::from(m.enabled), all + 1));
            if all > 0 {
                rows.push(("inventory_2", L!("Модов включено: {0} из {1}", on, all), true, None));
            }
            if self.match_now.on {
                rows.push(("swords", L!("Матч-режим включён: твои образы только на твоём герое"), true, None));
            }
        }
        let trouble = rows.iter().any(|r| !r.2);
        let list = div().flex().flex_col().gap_2().w_full().text_size(px(TEXT_SM)).children(rows.into_iter().map(|(ic, t, ok, act)| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(ic, 20.).text_color(if ok { installed() } else { warning() }))
                .child(div().flex_1().min_w_0().child(t))
                .children(act)
        }));
        (list, trouble)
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
        assert_eq!(note_points("- _new_ dota_english"), vec!["new dota_english"]);
        let wrapped = "### Fixed\n\n- **One** and\n  its [end](http://x).\n- Two\n\nwords\n\n### New\n- Three";
        assert_eq!(full_notes(wrapped), vec!["One and its end.", "Two", "Three"]);
        assert_eq!(full_notes("### One\ntext"), vec!["One"]);
    }
}
