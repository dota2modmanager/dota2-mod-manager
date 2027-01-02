//! My mods (renderer/library/LibraryScreen.tsx, Rows.tsx, Toolbar.tsx, styles/library.css): what is
//! installed, in the order the game loads it. The title, the toolbar, the event's rewards and the
//! "select all" line are the list's first row, then the mods, the cosmetics under a heading of
//! their own, and the files somebody put into the mods folder by hand. The ticks are the window's;
//! the switches and deletes go through the core into the game.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use gpui::{div, prelude::*, px, AnyElement, Context, Div, DragMoveEvent, FontWeight, SharedString, Stateful, Window};
use serde_json::json;

use super::home::section_h;
use super::lib_data::{is_delisted, stale_terrain_text, Ages, Cover, LibOverlay, RecExtra};
use super::lib_folder::{check_folder_lines, check_minify, check_no_matchmaking, check_repair, check_stuck};
use super::lib_info::pre_patch_title;
use super::lib_thumbs::{Pic, Want};
use super::lib_menu::{file_label_key, order_places, rec_label_key, DragGhost, DragMod};
use super::widgets::{btn, check_box, nothing_found, toggle_sw, view_title, Btn, Choice, Size};
use crate::feel::Lit;
use crate::motion::{CardIn, Enters};
use crate::chrome::ToastKind;
use crate::data::{External, Installed, Tag, TagKind};
use crate::dialog::{Body, Dialog, Level};
use crate::i18n::plural;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::kept;
use crate::theme::*;
use crate::words::cat_icon;
use crate::{Shell, L};

/// What My mods keeps between draws: the ticks (a record's id, or "pack/member" inside a pack),
/// the packs folded open, the list's measures, and the event's rewards.
#[derive(Default)]
pub struct LibraryState {
    pub sel: HashSet<String>,
    pub open: HashSet<String>,
    list: Option<(usize, u64, gpui::ListState)>,
    pub rewards: Rewards,
    /// the row menu open over the list (lib_menu.rs, ui/menu.ts)
    pub menu: Option<super::lib_menu::RowMenu>,
    /// the user's own names for rows, modLabels (library/labels.ts)
    pub labels: std::collections::HashMap<String, String>,
    /// each ordered row's place and zone ends, recomputed on every draw (order.ts loadOrder)
    pub order: std::collections::HashMap<String, (usize, bool, bool)>,
    /// the row under a carried mod and which half of it the pointer is in (drag.ts)
    pub drag_over: Option<(usize, bool)>,
    /// the rows' extras from mods:list (lib_data.rs): covers, patch, parts off, stale map
    pub extras: std::collections::HashMap<String, RecExtra>,
    /// a foreign file's covers, by its key (covers.ts rowFor)
    pub ext_covers: std::collections::HashMap<String, Vec<Cover>>,
    /// the catalog's terrain ages, asked once while a stale row waits (terrain-age.ts)
    pub ages: Option<Ages>,
    pub ages_asked: bool,
    /// the row a Shift-click range counts from (row-select.ts anchor)
    pub anchor: String,
    /// the one window open over the list: parts, picker, covers, pre-patch or stale map
    pub overlay: Option<LibOverlay>,
    /// lib_thumbs.rs: what each tile's picture is chosen from, the choices made, the catalog they were made for
    pub thumb_src: std::collections::HashMap<String, super::lib_thumbs::ThumbSrc>,
    pub thumb_cache: std::collections::HashMap<String, super::lib_thumbs::Pic>,
    pub thumb_for: usize,
    /// the built arcanas' art, asked for once (arcana:state)
    pub arcana: Option<super::lib_thumbs::ArcanaArt>,
    pub arcana_asked: bool,
    /// the item table was asked for, to find a hero's portrait by his name
    pub items_asked: bool,
    /// lib_banners.rs: the patch, the signed config's marks and the foreign files recognised
    pub banners: super::lib_banners::BannerFacts,
    pub banners_asked: bool,
    pub ext_matched: usize,
    /// mods:list verifyStuck: `(id, name)` of fonts/cursors Steam reverted without a cached archive
    pub stuck: Vec<(String, String)>,
    /// the banner's long runs: update all, adopt all, reinstall stuck, repair now
    pub banner_busy: bool,
    /// downloading a mod from a pasted link (`mods:importUrl`)
    pub import_url_busy: bool,
    /// monotonic guard for `mods:parts` requests (lib_parts.rs)
    pub parts_gen: u64,
}

/// views/library/rewards.ts: the road's count and the manifest's mods.
#[derive(Default)]
pub struct Rewards {
    pub asked: bool,
    pub road: Option<u64>,
    pub mods: Vec<serde_json::Value>,
    /// the manifest has answered
    pub read: bool,
    pub offline: bool,
    pub busy: HashSet<String>,
    pub gift_open: bool,
    pub gift_busy: bool,
}

/// RewardsShelf.tsx fmtSize: whole megabytes, kilobytes under one.
pub fn fmt_reward_size(bytes: f64) -> String {
    if bytes >= 1024. * 1024. {
        format!("{} {}", (bytes / (1024. * 1024.)).round() as u64, L!("МБ"))
    } else {
        format!("{} {}", ((bytes / 1024.).round() as u64).max(1), L!("КБ"))
    }
}

/// event/rewards.ts REWARD_LIST: the road's marks, then the site's gift and the login prize.
const MARKS: [(i64, &str, &str, &str); 7] = [
    (5000, "visibility", "Вид вардов", "5000"),
    (15000, "landscape", "Карта", "15000"),
    (30000, "local_shipping", "Курьер", "30000"),
    (50000, "pets", "Вид Рошана", "50000"),
    (80000, "person", "Набор героя", "80000"),
    (0, "redeem", "Подарок с сайта", "gift"),
    (-1, "card_giftcard", "Подарок за вход", "login"),
];

#[derive(Clone, Copy)]
enum Item {
    Head,
    Row(usize),
    CosHead,
    ExtHead,
    Ext(usize),
    Empty,
    Tail,
}

const fn member_key_sep() -> char {
    '/'
}

fn member_key(pack: &str, member: &str) -> String {
    format!("{pack}{}{member}", member_key_sep())
}

/// `.lib-tag` in its kind's colours.
fn lib_tag(t: &Tag) -> Div {
    let (fg, bg, bd) = match t.kind {
        TagKind::Plain => (primary(), alpha(primary(), 0.12), alpha(primary(), 0.28)),
        TagKind::Match => (success(), alpha(success(), 0.12), alpha(success(), 0.4)),
        TagKind::Schema => (primary(), primary_dim(), alpha(primary(), 0.45)),
        TagKind::Warn | TagKind::Covered => (warning(), alpha(warning(), 0.12), alpha(warning(), 0.4)),
        TagKind::Dup => (muted(), bg_elev(), border()),
    };
    div()
        .ml(px(4.))
        .flex_none()
        .max_w(px(260.))
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(9.))
        .py(px(2.))
        .rounded_full()
        .border_1()
        .border_color(bd)
        .bg(bg)
        .text_color(fg)
        .text_size(px(11.))
        .line_height(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .children(t.icon.map(|i| icon(i, 13.)))
        .child(div().truncate().child(t.text.clone()))
}

/// `.lib-pak`: the file as the mods folder names it.
fn pak_file(name: &str) -> Div {
    div().font_family(mono()).text_size(px(11.)).text_color(faint()).opacity(0.85).child(name.to_string())
}

impl Shell {
    /// Read once per visit: the event's road and the mods its marks pay.
    fn ask_rewards(&mut self, cx: &mut Context<Self>) {
        if self.lib.rewards.asked || !self.event_on {
            return;
        }
        self.lib.rewards.asked = true;
        self.call("event:road", vec![], cx, |this, r, cx| {
            if let Ok(v) = r {
                this.lib.rewards.road = v["downloads"].as_f64().map(|n| n as u64);
            }
            cx.notify();
        });
        self.call("event:rewardsManifest", vec![], cx, |this, r, cx| {
            this.lib.rewards.read = true;
            match r {
                Ok(v) if v["mods"].is_array() => this.lib.rewards.mods = v["mods"].as_array().cloned().unwrap_or_default(),
                _ => this.lib.rewards.offline = true,
            }
            cx.notify();
        });
    }

    /// How many records My mods shows.
    pub fn records_shown(&self) -> usize {
        self.installed.iter().filter(|m| !m.behind_looks).count()
    }

    /// The mods in load order (those with no numbered pak last) and the cosmetics, as the search
    /// leaves them (library/order.ts listParts).
    pub(crate) fn lib_parts(&self) -> (Vec<usize>, Vec<usize>) {
        let q = self.library_query.as_str();
        let shown: Vec<usize> = (0..self.installed.len())
            .filter(|&i| {
                let m = &self.installed[i];
                if m.category_id == "tools" || m.behind_looks {
                    return false;
                }
                // order.ts listParts: the user's own name is searched too
                let label = self.lib.labels.get(&rec_label_key(&m.id)).map_or("", String::as_str);
                crate::data::matches(q, &format!("{} {} {label}", m.name, m.sub)) || m.members.iter().any(|x| crate::data::matches(q, &x.name))
            })
            .collect();
        let mut mods: Vec<usize> = shown.iter().copied().filter(|&i| !self.installed[i].cosmetic).collect();
        mods.sort_by_key(|&i| self.installed[i].pak_no.unwrap_or(u32::MAX));
        let mut cos: Vec<usize> = shown.into_iter().filter(|&i| self.installed[i].cosmetic).collect();
        let by = self.kept.text(kept::LIBRARY_SORT);
        if !by.is_empty() {
            // the name the row leads with: the user's own before the mod's
            let name = |i: usize| {
                let m = &self.installed[i];
                self.lib.labels.get(&rec_label_key(&m.id)).filter(|l| !l.is_empty()).map_or(m.name.as_ref(), String::as_str).to_lowercase()
            };
            for list in [&mut mods, &mut cos] {
                match by {
                    "date" => list.sort_by_key(|&i| std::cmp::Reverse(self.installed[i].installed_at)),
                    "category" => list.sort_by_cached_key(|&i| (self.installed[i].sub.to_lowercase(), name(i))),
                    _ => list.sort_by_cached_key(|&i| name(i)),
                }
            }
        }
        (mods, cos)
    }

    fn lib_items(&self) -> Vec<Item> {
        let (mods, cos) = self.lib_parts();
        let mut out = vec![Item::Head];
        if self.installed.iter().all(|m| m.category_id == "tools") || (mods.is_empty() && cos.is_empty()) {
            out.push(Item::Empty);
        }
        out.extend(mods.into_iter().map(Item::Row));
        if !cos.is_empty() {
            out.push(Item::CosHead);
            out.extend(cos.into_iter().map(Item::Row));
        }
        if !self.external.is_empty() {
            out.push(Item::ExtHead);
            out.extend((0..self.external.len()).map(Item::Ext));
        }
        out.push(Item::Tail);
        out
    }

    pub fn my_mods_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        self.ask_rewards(cx);
        self.ensure_ages(cx);
        self.lib.order = order_places(&self.lib_order());
        let items = self.lib_items();
        // what the rows show: a change of it measures them again, where they stand
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for m in &self.installed {
            (&m.id, m.enabled, m.tags.len(), m.members.len(), self.lib.open.contains(&m.id)).hash(&mut h);
        }
        // a name of the user's own can wrap the line
        self.lib.labels.values().map(String::len).sum::<usize>().hash(&mut h);
        (
            self.external.len(),
            self.lib.rewards.mods.len(),
            self.lib.rewards.road,
            self.lib.rewards.gift_open,
            self.lib.rewards.gift_busy,
            self.account.as_ref().is_some_and(|a| a.name.is_some()),
            self.event_on,
            (self.library_query.as_str(), self.kept.text(kept::LIBRARY_SORT)),
            self.lib.banners.rev,
            self.lib.banner_busy,
            self.lib.import_url_busy,
        )
            .hash(&mut h);
        let sig = h.finish();
        let state = match &self.lib.list {
            Some((n, was, st)) if *n == items.len() => {
                if *was != sig {
                    st.remeasure();
                }
                st.clone()
            }
            Some((_, _, st)) => {
                st.reset(items.len());
                st.clone()
            }
            None => gpui::ListState::new(items.len(), gpui::ListAlignment::Top, px(800.)),
        };
        self.lib.list = Some((items.len(), sig, state.clone()));
        let scroll = state.clone();
        let list = gpui::list(
            state,
            cx.processor(move |this, ix: usize, window, cx| {
                let body = match items.get(ix).copied() {
                    Some(Item::Head) => this.lib_head(window, cx),
                    Some(Item::Row(i)) => this.lib_row(i, window, cx),
                    Some(Item::CosHead) => this.cos_head(cx),
                    Some(Item::ExtHead) => this.ext_head(),
                    Some(Item::Ext(i)) => this.ext_row(i, window, cx),
                    Some(Item::Empty) if this.installed.iter().all(|m| m.category_id == "tools") => div()
                        .w_full()
                        .py(px(48.))
                        .flex()
                        .justify_center()
                        .text_color(muted())
                        .child(L!("Пока ничего не установлено — загляни в Каталог"))
                        .into_any_element(),
                    Some(Item::Empty) => {
                        let clear = |this: &mut Self, cx: &mut Context<Self>| this.library_input.update(cx, |i, cx| i.set_text("", cx));
                        nothing_found("libReset", false, clear, cx).into_any_element()
                    }
                    Some(Item::Tail) | None => div().h(px(90. + 72.)).into_any_element(),
                };
                // library.css `.lib-row`'s entrance
                let rows = CardIn { step_ms: 18., dur_ms: 350., most: 20, ..this.cards_in() };
                div().px(px(26.)).when(matches!(items.get(ix), Some(Item::Row(_) | Item::Ext(_))), |d| d.enters(rows, ix)).child(body).into_any_element()
            }),
        )
        .flex_1();
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            // drag.ts tick: the list scrolls itself near its edges
            .on_drag_move(cx.listener(move |_, e: &DragMoveEvent<DragMod>, _, _| {
                let (y, edge) = (e.event.position.y, px(76.));
                let (top, bottom) = (e.bounds.top() + edge - y, y - (e.bounds.bottom() - edge));
                if top > px(0.) {
                    scroll.scroll_by(-top / 3.);
                } else if bottom > px(0.) {
                    scroll.scroll_by(bottom / 3.);
                }
            }))
            .child(list)
            .children(self.bulk_bar(cx))
            .children(self.lib_menu_layer(cx))
    }

    /// The title, the toolbar, the rewards and the "select all" line (Toolbar.tsx).
    fn lib_head(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let all = self.installed.iter().filter(|m| m.category_id != "tools" && !m.behind_looks).count();
        let on = if self.master_off { 0 } else { self.installed.iter().filter(|m| m.category_id != "tools" && !m.behind_looks && m.enabled).count() };
        let (slots, ceil) = self.slots.unwrap_or((0, 0));
        let stats = format!(
            "{all} {} · {on} {} · {slots}/{ceil} {}",
            plural(all as i64, "мод", "мода", "модов"),
            L!("вкл"),
            plural(ceil as i64, "слота", "слотов", "слотов")
        );
        let has_query = !self.library_query.is_empty();
        let sort = self.dropdown(
            "librarySort",
            "sort",
            self.kept.text(kept::LIBRARY_SORT),
            None,
            None,
            [
                ("", L!("В порядке загрузки")),
                ("name", L!("По имени А-Я")),
                ("date", L!("Сначала новые")),
                ("category", L!("По категории")),
            ]
            .map(|(v, label)| Choice { value: v.into(), label })
            .into(),
            |this, v, _| this.kept.set(kept::LIBRARY_SORT, json!(v)),
            cx,
        );
        let toolbar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .mb_4()
            .child(
                div()
                    .min_w(px(220.))
                    .w(px(246.))
                    .h(px(34.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .child(icon("search", 16.).text_color(faint()))
                    .child(div().flex_1().min_w_0().text_size(px(13.)).child(self.library_input.clone()))
                    .when(has_query, |d| {
                        d.child(
                            div()
                                .id("libSearchClear")
                                .cursor_pointer()
                                .text_color(faint())
                                .hover(|s| s.text_color(text()))
                                .child(icon("close", 16.))
                                .on_click(cx.listener(|this, _, _, cx| this.library_input.update(cx, |i, cx| i.set_text("", cx)))),
                        )
                    }),
            )
            .child(sort)
            .child(div().mr_auto().text_size(px(13.)).text_color(muted()).child(stats))
            .child(btn("installCheckBtn", Btn::Plain, Size::Sm, Some("fact_check"), L!("Проверить установку")).on_click(cx.listener(|this, _, window, cx| this.install_check(window, cx))))
            .child(btn("importVpkBtn", Btn::Plain, Size::Sm, Some("upload_file"), L!("Импорт VPK")).on_click(cx.listener(|this, _, _, cx| this.import("mods:importDialog", cx))))
            .child(btn("importFolderBtn", Btn::Plain, Size::Sm, Some("drive_folder_upload"), L!("Импорт папки")).on_click(cx.listener(|this, _, _, cx| this.import("mods:importFolderDialog", cx))))
            .child({
                let busy = self.lib.import_url_busy;
                btn("importUrlBtn", Btn::Plain, Size::Sm, Some("link"), if busy { L!("Скачивание…") } else { L!("По ссылке") })
                    .when(busy, |b| b.opacity(0.5))
                    .when(!busy, |b| b.on_click(cx.listener(|this, _, window, cx| this.import_url_dialog(window, cx))))
            });

        let (shown_mods, _) = self.lib_parts();
        let mods: Vec<String> = shown_mods.iter().filter(|&&i| !self.installed[i].font).map(|&i| self.installed[i].id.clone()).collect();
        let n = mods.iter().filter(|id| self.lib.sel.contains(*id)).count();
        let master_off = self.master_off;
        let list_head = (!shown_mods.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .pt(px(2.))
                .px(px(4.))
                .pb(px(12.))
                .text_size(px(12.5))
                .text_color(muted())
                .child(
                    div()
                        .id("selAll")
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .cursor_pointer()
                        .text_color(text())
                        .font_weight(FontWeight::MEDIUM)
                        .child(check_box(n > 0 && n == mods.len(), n > 0 && n < mods.len()))
                        .child(L!("Выбрать всё"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let all_on = mods.iter().all(|id| this.lib.sel.contains(id));
                            for id in &mods {
                                if all_on {
                                    this.lib.sel.remove(id);
                                } else {
                                    this.lib.sel.insert(id.clone());
                                }
                            }
                            cx.notify();
                        })),
                )
                .child(div().text_size(px(11.5)).text_color(faint()).child(L!("Отметь моды галочками — объединить в пак или массово управлять")))
                .child(div().flex_1())
                .child(
                    btn("enableAllBtn", Btn::Ghost, Size::Xs, None, L!("Включить все"))
                        .when(master_off, |d| d.opacity(0.45))
                        .on_click(cx.listener(|this, _, _, cx| this.set_all(true, cx))),
                )
                .child(
                    btn("disableAllBtn", Btn::Ghost, Size::Xs, None, L!("Выключить все"))
                        .when(master_off, |d| d.opacity(0.45))
                        .on_click(cx.listener(|this, _, _, cx| this.set_all(false, cx))),
                )
        });
        div()
            .pt(px(22.))
            .child(div().mb_4().child(view_title(L!("Мои моды"))))
            .children(self.lib_banners(cx))
            .child(toolbar)
            .children(self.rewards_shelf(window, cx))
            .children(list_head)
            .into_any_element()
    }

    /// RewardsShelf.tsx: one card per mark of the road, while the event runs.
    fn rewards_shelf(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.event_on {
            return None;
        }
        let road = self.lib.rewards.road.unwrap_or(0) as i64;
        let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
        let fmt = |n: i64| {
            let s = n.to_string();
            let mut out = String::new();
            for (i, c) in s.chars().enumerate() {
                if i > 0 && (s.len() - i).is_multiple_of(3) {
                    out.push(if ru { '\u{a0}' } else { ',' });
                }
                out.push(c);
            }
            out
        };
        let mut cards = vec![];
        let signed_in = self.account.as_ref().is_some_and(|a| a.name.is_some());
        let mut gift_unlocked = self.lib.rewards.gift_open;
        let avail_w = (f32::from(window.viewport_size().width) - 52.).max(150.);
        // library.css .lib-reward-row: repeat(auto-fit, minmax(150px, 1fr))
        let cols = (((avail_w + 8.) / (150. + 8.)).floor() as u16).clamp(1, MARKS.len() as u16);
        for (at, ic, label, slot) in MARKS {
            let secret = at <= 0;
            let m = self.lib.rewards.mods.iter().find(|m| m["slot"] == slot).cloned();
            let id = m.as_ref().and_then(|m| m["id"].as_str()).map(str::to_string);
            let en_name = m.as_ref().and_then(|m| m["name"]["en"].as_str()).map(str::to_string);
            let name = m.as_ref().and_then(|m| if ru { m["name"]["ru"].as_str() } else { None }.or(m["name"]["en"].as_str())).map(str::to_string);
            let preview_url = m.as_ref().and_then(|m| m["preview"].as_str()).filter(|s| !s.is_empty()).map(str::to_string);
            let size = m.as_ref().and_then(|m| m["size"].as_f64()).filter(|n| n.is_finite() && *n > 0.);
            let rec = id.as_ref().and_then(|id| {
                let en = en_name.as_deref().unwrap_or("");
                let kind = m.as_ref().and_then(|m| m["kind"].as_str()).unwrap_or("");
                self.installed
                    .iter()
                    .find(|r| r.source.as_deref() == Some(&format!("event:{id}")) || (r.category_id == kind && r.catalog_name == en))
                    .map(|r| r.id.clone())
            });
            let open = match at {
                0 => {
                    if rec.is_some() {
                        gift_unlocked = true;
                    }
                    gift_unlocked
                }
                -1 => signed_in || rec.is_some(),
                _ => road >= at,
            };
            let title = if !open && secret { "???".to_string() } else if open { name.clone().unwrap_or_else(|| L!(label)) } else { L!(label) };
            let busy = id.as_ref().is_some_and(|i| self.lib.rewards.busy.contains(i));
            let pct = if busy {
                self.progress
                    .as_ref()
                    .filter(|p| en_name.as_deref() == Some(p.label.as_str()))
                    .and_then(|p| p.fraction)
                    .map(|f| ((f * 100.).floor() as u64).min(99))
            } else {
                None
            };
            // RewardsShelf.tsx RewardPic: manifest webp inside the 44px circle once unlocked, icon fallback
            let pic = if open {
                preview_url.as_deref().and_then(|u| self.picture_url(u, cx))
            } else {
                None
            };
            let gift = if let Some(img) = pic {
                div()
                    .size(px(44.))
                    .flex_none()
                    .rounded_full()
                    .overflow_hidden()
                    .border_2()
                    .border_color(primary())
                    .shadow(vec![shadow_of(primary_glow(), 0., 0., 14.)])
                    .child(crate::cover_of(Some(img), gpui::Corners::all(px(20.))))
            } else {
                div()
                    .size(px(44.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_color(if open { on_primary() } else { muted() })
                    .when(open, |d| {
                        d.border_2()
                            .border_color(primary())
                            .bg(gpui::linear_gradient(135., gpui::linear_color_stop(primary(), 0.), gpui::linear_color_stop(accent(), 1.)))
                            .shadow(vec![shadow_of(primary_glow(), 0., 0., 14.)])
                    })
                    .when(!open, |d| d.bg(surface_solid()).border_2().border_color(border_strong()))
                    .child(icon(if !open && secret { "help" } else { ic }, 22.))
            };
            let mut card = div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .py(px(12.))
                .px(px(8.))
                .bg(surface())
                .border_1()
                .border_color(border())
                .rounded(px(RADIUS_SM))
                .when(!open, |d| d.opacity(if secret { 0.75 } else { 0.5 }))
                .child(gift)
                .child(
                    div()
                        .text_size(px(TEXT_SM))
                        .font_weight(FontWeight::BOLD)
                        .text_center()
                        .when(!open && secret, |d| d.text_color(muted()))
                        .child(title),
                )
                .when_some(size.filter(|_| open), |d, bytes| {
                    d.child(div().text_size(px(TEXT_XS)).text_color(muted()).opacity(0.8).child(fmt_reward_size(bytes)))
                });
            if !open && !secret {
                card = card.child(div().text_size(px(TEXT_XS)).text_color(muted()).text_center().child(L!("Откроется на {0} скачиваний", fmt(at))));
            } else if open && id.is_none() {
                card = card.child(div().text_size(px(TEXT_XS)).text_color(muted()).child(if self.lib.rewards.read { L!("Готовится") } else { L!("Проверяю…") }));
            } else if let (true, Some(rid)) = (open, rec) {
                card = card
                    .child(div().flex().items_center().gap_1().text_size(px(TEXT_XS)).text_color(success()).child(icon("check_circle", 14.)).child(L!("Установлено")))
                    .child(btn(("rewardDel", at as usize), Btn::Plain, Size::Xs, Some("delete"), L!("Удалить")).on_click(cx.listener(move |this, _, window, cx| this.ask_remove(rid.clone(), window, cx))));
            } else if open {
                let id = id.clone().unwrap_or_default();
                card = card.child(if busy {
                    let lbl = match pct {
                        Some(p) => L!("Скачиваю {0}%", p),
                        None => L!("Ставлю…"),
                    };
                    btn(("rewardBusy", at as usize), Btn::Plain, Size::Xs, Some("download"), lbl).opacity(0.45)
                } else {
                    btn(("rewardGet", at as usize), Btn::Primary, Size::Xs, Some("download"), L!("Скачать")).on_click(cx.listener(move |this, _, _, cx| {
                        if !this.settings.dota_path_valid {
                            this.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
                            return;
                        }
                        this.lib.rewards.busy.insert(id.clone());
                        let done = id.clone();
                        // call_raw: already-installed rewards return `{ error, already: true }`
                        this.call_raw("event:rewardInstall", vec![json!({ "id": id })], cx, move |this, r, cx| {
                            this.lib.rewards.busy.remove(&done);
                            if let Err(e) = &r {
                                this.toast(e.clone(), ToastKind::Error, cx);
                            }
                            if let Ok(v) = &r
                                && let Some(e) = v["error"].as_str().filter(|_| v["already"] != true)
                            {
                                this.toast(e.to_string(), ToastKind::Error, cx);
                            }
                            this.load_library(cx);
                        });
                        cx.notify();
                    }))
                });
            }
            cards.push(card.into_any_element());
        }
        Some(
            div()
                .mb_4()
                .child(section_h("emoji_events", L!("Награды ивента")))
                .child(div().mb_4().text_size(px(TEXT_SM)).text_color(muted()).child(if self.lib.rewards.offline && self.lib.rewards.mods.is_empty() {
                    L!("Награды недоступны без сети")
                } else {
                    L!("Награды за общую дорогу. Удалил — можно скачать снова")
                }))
                .child(div().grid().grid_cols(cols).gap_2().children(cards))
                .when(!gift_unlocked, |d| d.child(self.gift_code(cx)))
                .into_any_element(),
        )
    }

    /// The gift code's line (RewardsShelf.tsx GiftCode, controls.css .btn:disabled).
    fn gift_code(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let code = self.gift_input.read(cx).text().trim().to_string();
        let busy = self.lib.rewards.gift_busy;
        let disabled = busy || code.is_empty();
        // controls.css .btn:disabled: opacity 0.45, default cursor, no glow shadow or hover
        let redeem = if disabled {
            div()
                .id("giftRedeem")
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .py(px(4.))
                .px(px(10.))
                .rounded_full()
                .border_1()
                .border_color(gpui::transparent_black())
                .bg(primary())
                .text_color(on_primary())
                .text_size(px(12.))
                .line_height(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .opacity(0.45)
                .child(if busy { L!("Ставлю…") } else { L!("Получить") })
        } else {
            btn("giftRedeem", Btn::Primary, Size::Xs, None, L!("Получить")).on_click(cx.listener(move |this, _, _, cx| {
                let code = this.gift_input.read(cx).text().trim().to_string();
                if code.is_empty() || this.lib.rewards.gift_busy {
                    return;
                }
                this.lib.rewards.gift_busy = true;
                this.call("event:giftRedeem", vec![json!(code)], cx, |this, r, cx| {
                    this.lib.rewards.gift_busy = false;
                    match r {
                        Ok(v) if v["error"].is_null() => {
                            this.lib.rewards.gift_open = true;
                            this.gift_input.update(cx, |i, cx| i.set_text("", cx));
                            this.event_open_reveal(cx);
                            this.load_library(cx);
                        }
                        Ok(v) => this.toast(super::event_model::gift_refusal(v["error"].as_str().unwrap_or("")), ToastKind::Info, cx),
                        Err(e) => this.toast(super::event_model::gift_refusal(&e), ToastKind::Info, cx),
                    }
                });
                cx.notify();
            }))
        };
        div()
            .mt_2()
            .max_w(px(360.))
            .flex()
            .items_center()
            .gap_2()
            .child(icon("redeem", 18.).text_color(muted()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(10.))
                    .py(px(6.))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(border())
                    .rounded(px(RADIUS_SM))
                    .text_size(px(TEXT_SM))
                    .when(busy, |d| d.opacity(0.45))
                    .child(self.gift_input.clone()),
            )
            .child(redeem)
            .into_any_element()
    }

    /// Rows.tsx ModRow / PackRow: grip, tick, picture, name with its pills, what it is and its
    /// file, the switch and Delete; an open pack's members under it.
    fn lib_row(&mut self, i: usize, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let master_off = self.master_off;
        let thumb = self.lib_thumb(i, cx);
        let m = &self.installed[i];
        let id = m.id.clone();
        let on = m.enabled && !master_off;
        let selected = self.lib.sel.contains(&id);
        let open = self.lib.open.contains(&id);
        let group = SharedString::from(format!("row-{id}"));
        let n = m.members.len();
        // rows.ts: the user's own name leads, the one the mod came with goes under it
        let label = self.lib.labels.get(&rec_label_key(&id)).cloned();
        // a row is carried to another place in the load order, which another order does not show
        let place = self.lib.order.get(&id).map(|p| p.0).filter(|_| self.kept.text(kept::LIBRARY_SORT).is_empty());
        let mut name_line = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(4.))
            .gap_y(px(2.))
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().child(label.clone().unwrap_or_else(|| {
                if !m.pack && m.category_id != "imported" && m.name.as_ref() == m.catalog_name {
                    crate::words::catalog_name(&m.catalog_name)
                } else {
                    m.name.to_string()
                }
            })))
            .children(m.style_label.clone().map(|s| div().text_size(px(TEXT_XS)).text_color(primary()).child(format!("({})", crate::words::catalog_label(&s)))));
        if m.pack {
            name_line = name_line.child(lib_tag(&Tag {
                kind: TagKind::Schema,
                icon: None,
                text: L!("Пак · {0} {1}", n, plural(n as i64, "мод", "мода", "модов")),
                title: String::new(),
            }));
        }
        name_line = name_line.children(self.row_tags(i).iter().map(|t| self.pill(t, &id, cx)));
        let meta = if m.pack {
            L!("{0} из {1} включено", if master_off { 0 } else { m.members.iter().filter(|x| x.enabled).count() }, n)
        } else {
            m.sub.to_string()
        };
        let meta = if label.is_some() { format!("{} · {meta}", m.name) } else { meta };
        let menu_id = id.clone();
        let row = div()
            .id(SharedString::from(format!("lib-{id}")))
            .named(|| Mark::new(format!("row:{}", m.name)).on(on))
            .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| this.open_row_menu(&menu_id, e.position, cx)))
            // row-select.ts: Ctrl or Shift on the row body picks it; fonts have no tick box
            .when(!m.font, |d| {
                let click_id = id.clone();
                d.on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                    let m = e.modifiers();
                    if m.control || m.platform || m.shift {
                        this.row_click(&click_id, m.control || m.platform, m.shift, cx);
                    }
                }))
            })
            .group(group.clone())
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .opacity(if on { 1. } else { 0.5 })
            .when(selected, |d| d.border_color(primary()).bg(primary_dim()))
            .when(!selected, |d| d.border_color(border()).bg(surface()).lit(surface_hover(), Some(border_strong())))
            .child(if let Some(from) = place {
                let carried: SharedString = label.clone().map_or_else(|| m.name.clone(), Into::into);
                div()
                    .id(SharedString::from(format!("grip-{id}")))
                    .cursor_grab()
                    .on_drag(DragMod { id: id.clone(), from }, move |_, _, _, cx| cx.new(|_| DragGhost { name: carried.to_string() }))
                    .w(px(22.))
                    .h(px(30.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(muted())
                    .invisible()
                    .group_hover(group.clone(), |s| s.visible())
                    .child(icon("drag_indicator", 18.))
                    .into_any_element()
            } else {
                div().w(px(22.)).flex_none().into_any_element()
            })
            .child(if m.font {
                div().w(px(18.)).flex_none().into_any_element()
            } else {
                let tick = id.clone();
                div()
                    .id(SharedString::from(format!("tick-{id}")))
                    .child(check_box(selected, false))
                    // row-select.ts: a plain tick flips it, Shift ticks a range from the anchor
                    .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                        // row-select.ts CONTROLS: the tick's own click must not reach the row too
                        cx.stop_propagation();
                        let m = e.modifiers();
                        this.row_click(&tick, m.control || m.platform, m.shift, cx);
                    }))
                    .into_any_element()
            })
            .when(m.pack, |d| {
                let fold = id.clone();
                d.child(
                    div()
                        .id(SharedString::from(format!("expand-{id}")))
                        .p_1()
                        .flex_none()
                        .text_color(muted())
                        .cursor_pointer()
                        .child(super::widgets::chevron(open, -1., 0., 20., muted()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if !this.lib.open.remove(&fold) {
                                this.lib.open.insert(fold.clone());
                            }
                            cx.notify();
                        })),
                )
            })
            .child(thumb)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .named(|| Mark::new(format!("row-name:{}", m.name)))
                    .child(name_line)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_baseline()
                            .gap(px(10.))
                            .text_size(px(11.5))
                            .text_color(muted())
                            .child(meta)
                            .children(m.pak_file.as_deref().map(pak_file)),
                    ),
            )
            .child({
                let (toggle_id, del_id, adopt_id) = (id.clone(), id.clone(), id.clone());
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(if m.font {
                        div().text_size(px(11.5)).text_color(faint()).child(L!("всегда активен")).into_any_element()
                    } else {
                        div()
                            .id(SharedString::from(format!("sw-{id}")))
                            .named(|| Mark::new(format!("row-switch:{}", m.name)).on(on).off(master_off))
                            .when(master_off, |d| d.opacity(0.4))
                            .child(toggle_sw(on, false))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if this.master_off {
                                    return;
                                }
                                let Some(m) = this.installed.iter().find(|m| m.id == toggle_id) else { return };
                                let args = vec![json!(m.id), json!(!m.enabled)];
                                this.call("mods:setEnabled", args, cx, |this, r, cx| this.reloaded(r, cx));
                            }))
                            .into_any_element()
                    })
                    .when(m.matched, |d| {
                        d.child(btn(SharedString::from(format!("adopt-{id}")), Btn::Primary, Size::Sm, Some("library_add_check"), L!("Привязать")).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.call("mods:adoptMod", vec![json!(adopt_id), serde_json::Value::Null], cx, |this, r, cx| {
                                    match r {
                                        Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                                        Ok(v) => this.toast(L!("Привязан к каталогу: «{0}»", v["name"].as_str().unwrap_or("")), ToastKind::Ok, cx),
                                        Err(e) => this.toast(e, ToastKind::Error, cx),
                                    }
                                    this.load_library(cx);
                                });
                            }),
                        ))
                    })
                    .child(
                        btn(SharedString::from(format!("del-{id}")), Btn::Danger, Size::Sm, None, L!("Удалить"))
                            .named(|| Mark::new(format!("row-remove:{}", m.name)))
                            .on_click(cx.listener(move |this, _, window, cx| this.ask_remove(del_id.clone(), window, cx))),
                    )
            });
        let members = (m.pack && open).then(|| self.pack_members(i, cx));
        // where a carried mod would land: a line over or under this row
        let line = place
            .filter(|_| cx.has_active_drag())
            .and_then(|at| self.lib.drag_over.filter(|o| o.0 == at))
            .map(|(_, before)| {
                let d = div().absolute().left_0().right_0().h(px(2.)).rounded_full().bg(primary());
                if before { d.top(px(-5.)) } else { d.bottom(px(3.)) }
            });
        div()
            .relative()
            .pb_2()
            .when_some(place, |d, at| {
                d.on_drag_move(cx.listener(move |this, e: &DragMoveEvent<DragMod>, _, cx| {
                    if !e.bounds.contains(&e.event.position) {
                        return;
                    }
                    let over = Some((at, e.event.position.y < e.bounds.center().y));
                    if this.lib.drag_over != over {
                        this.lib.drag_over = over;
                        cx.notify();
                    }
                }))
                .on_drop(cx.listener(|this, drag: &DragMod, _, cx| this.drop_mod(drag, cx)))
            })
            .child(row)
            .children(members)
            .children(line)
            .into_any_element()
    }

    /// `.lib-thumb` (thumbs.ts, Thumb.tsx): the picture of the record, a pack's first four, a
    /// look's own picture, or the category's glyph while there is none.
    fn lib_thumb(&mut self, i: usize, cx: &mut Context<Self>) -> Div {
        self.lib_thumb_in(i, 76., 47., cx)
    }

    pub(crate) fn lib_thumb_in(&mut self, i: usize, w: f32, h: f32, cx: &mut Context<Self>) -> Div {
        let frame = || div().w(px(w)).h(px(h)).flex_none().rounded(px(RADIUS_XS)).overflow_hidden().bg(bg_elev()).flex().items_center().justify_center();
        let m = &self.installed[i];
        let (id, cat, cosmetic) = (m.id.clone(), cat_icon(&m.category_id), m.cosmetic);
        if m.pack {
            let members: Vec<(String, &'static str)> = m.members.iter().take(4).map(|x| (member_key(&m.id, &x.id), cat_icon("other"))).collect();
            let cells: Vec<Pic> = members.iter().map(|(k, _)| self.thumb_pic(k, Want::Cell)).collect();
            if cells.iter().all(|c| matches!(c, Pic::None)) {
                // rows.ts packRow: four empty boxes say less than the "several heroes" stand-in
                let stand_in = Pic::Chain { key: "generic:pack".into(), icon: Some("auto_awesome") };
                return frame().child(self.pic_view(&stand_in, Some("auto_awesome"), RADIUS_XS, cx));
            }
            let mut out: Vec<AnyElement> = vec![];
            for (k, pic) in cells.into_iter().enumerate() {
                out.push(match pic {
                    // the frame's rounding, on the corner of the frame each cell sits in
                    Pic::Rel(p) => {
                        let r = px(RADIUS_XS);
                        let z = px(0.);
                        let c = gpui::Corners {
                            top_left: if k == 0 { r } else { z },
                            top_right: if k == 1 { r } else { z },
                            bottom_left: if k == 2 { r } else { z },
                            bottom_right: if k == 3 { r } else { z },
                        };
                        div().size_full().overflow_hidden().child(crate::cover_of(self.picture(&p, cx), c)).into_any_element()
                    }
                    _ => {
                        let glyph = self.installed[i].members.get(k).map_or("other", |x| self.lib.thumb_src.get(&member_key(&id, &x.id)).map_or("other", |s| s.category_id.as_str()));
                        div().size_full().bg(surface_solid()).flex().items_center().justify_center().child(icon(cat_icon(glyph), 16.).text_color(faint())).into_any_element()
                    }
                });
            }
            while out.len() < 4 {
                out.push(div().size_full().bg(surface_solid()).into_any_element());
            }
            return frame().bg(bg_deep()).child(div().size_full().grid().grid_cols(2).gap(px(1.)).children(out));
        }
        if cosmetic {
            // CosmeticThumb: the look's own picture by its name, its slot's glyph until then
            let src = self.lib.thumb_src.get(&id);
            let slot = src.and_then(|s| s.slot.clone()).unwrap_or_default();
            let glyph = crate::words::cosmetic_meta(if slot.starts_with("item:") { "items" } else { &slot }).1;
            let name = self.installed[i].catalog_name.clone();
            return frame().child(match self.item_icon(&name, cx) {
                Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(RADIUS_XS))),
                None => icon(glyph, 20.).text_color(faint()).into_any_element(),
            });
        }
        let pic = self.thumb_pic(&id, Want::Rec);
        let frame = frame().named(|| {
            let failed = matches!(&pic, Pic::Rel(p) if matches!(self.previews.slots.get(p), Some(crate::previews::Slot::Missing(_))));
            Mark::new(format!("row-picture:{}", self.installed[i].name)).on(!failed)
        });
        frame.child(self.pic_view(&pic, Some(cat), RADIUS_XS, cx))
    }

    /// rows.ts modRow: the record's pills plus "убран из каталога" (delisted.ts), with the patch and
    /// stale-map titles the row's own extras carry (pre-patch.ts, terrain-age.ts staleTerrainText).
    fn row_tags(&self, i: usize) -> Vec<Tag> {
        let m = &self.installed[i];
        let mut tags = m.tags.clone();
        let e = self.lib.extras.get(&m.id);
        for t in tags.iter_mut() {
            if t.text == L!("до патча") {
                if let Some(p) = e.and_then(|e| e.pre_patch.as_ref()) {
                    t.title = pre_patch_title(p);
                }
            } else if t.text == L!("старая карта") {
                t.title = stale_terrain_text(self.row_stale_fix(&m.id));
            }
        }
        if !m.turns.is_empty() {
            let others: Vec<&str> = self.installed.iter().filter(|x| m.turns.contains(&x.id)).map(|x| x.name.as_ref()).collect();
            tags.push(Tag {
                kind: TagKind::Plain,
                icon: Some("shuffle"),
                text: L!("по очереди"),
                title: L!("Чередуется с: {0}. Каждый раз, когда закрываешь Доту, включается другой.", others.join(", ")),
            });
        }
        let file_ref = e.and_then(|e| e.file_ref.as_deref());
        if let Some((revoked, title)) = self.config_issue(i) {
            tags.push(Tag {
                kind: TagKind::Warn,
                icon: Some(if revoked { "gpp_bad" } else { "report" }),
                text: if revoked { L!("отозван") } else { L!("известная проблема") },
                title,
            });
        } else if is_delisted(&self.catalog, &m.category_id, &m.catalog_name, file_ref, m.pack) {
            tags.push(Tag {
                kind: TagKind::Warn,
                icon: Some("block"),
                text: L!("убран из каталога"),
                title: L!("Этого мода больше нет в каталоге: его сняли автор или каталог, обновлений не будет. Если в игре с ним что-то не так, удали его."),
            });
        }
        tags
    }

    /// rows.ts Tag.opens: a pill that opens a window — "перекрыт" the covers, "до патча" the patch,
    /// "старая карта" the stale-map fix (only when one is on offer). The rest are plain pills.
    fn pill(&self, t: &Tag, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let kind = if t.text == L!("перекрыт") {
            Some(0)
        } else if t.text == L!("до патча") {
            Some(1)
        } else if t.text == L!("старая карта") && self.row_stale_fix(id).actionable() {
            Some(2)
        } else {
            None
        };
        let Some(kind) = kind else { return lib_tag(t).into_any_element() };
        let pid = id.to_string();
        div()
            .id(SharedString::from(format!("pill-{id}-{}", t.text)))
            .flex_none()
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .child(lib_tag(t))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                match kind {
                    0 => this.open_covers(pid.clone(), cx),
                    1 => this.open_prepatch(pid.clone(), cx),
                    _ => this.open_stalemap(pid.clone(), cx),
                }
            }))
            .into_any_element()
    }

    /// `.pack-members`: an open pack's mods, each with its own switch and a way out of the pack.
    fn pack_members(&mut self, i: usize, cx: &mut Context<Self>) -> Div {
        let master_off = self.master_off;
        let pack = self.installed[i].id.clone();
        let members = self.installed[i].members.clone();
        div()
            .mt(px(2.))
            .mb(px(0.))
            .ml(px(40.))
            .pl(px(14.))
            .border_l_2()
            .border_color(border())
            .pt_2()
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(members.into_iter().map(|x| {
                let key = member_key(&pack, &x.id);
                let selected = self.lib.sel.contains(&key);
                let on = x.enabled && !master_off;
                let pic = self.thumb_pic(&key, Want::Rec);
                let thumb = self.pic_view(&pic, None, 6., cx);
                let (tick, sw, rm, pk, pk2) = (key.clone(), x.id.clone(), x.id.clone(), pack.clone(), pack.clone());
                div()
                    .id(SharedString::from(format!("mrow-{key}")))
                    .on_click(cx.listener({
                        let rk = key.clone();
                        move |this, e: &gpui::ClickEvent, _, cx| {
                            let m = e.modifiers();
                            if m.control || m.platform || m.shift {
                                this.row_click(&rk, m.control || m.platform, m.shift, cx);
                            }
                        }
                    }))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(RADIUS_XS))
                    .border_1()
                    .when(selected, |d| d.border_color(primary()).bg(primary_dim()))
                    .when(!selected, |d| d.border_color(border()).bg(surface()))
                    .child(
                        div()
                            .id(SharedString::from(format!("mtick-{key}")))
                            .child(check_box(selected, false))
                            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                                cx.stop_propagation();
                                let m = e.modifiers();
                                this.row_click(&tick, m.control || m.platform, m.shift, cx);
                            })),
                    )
                    .child(div().w(px(40.)).h(px(26.)).flex_none().rounded(px(6.)).overflow_hidden().bg(surface_solid()).child(thumb))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .opacity(if on { 1. } else { 0.5 })
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(if x.category_id == "imported" { x.name.clone() } else { crate::words::catalog_name(&x.name) })
                                    .children(x.style_label.clone().map(|s| div().text_size(px(TEXT_XS)).text_color(primary()).child(format!("({})", crate::words::catalog_label(&s))))),
                            )
                            .child(div().text_size(px(11.)).text_color(muted()).child(x.meta.clone())),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("msw-{key}")))
                            .when(master_off, |d| d.opacity(0.4))
                            .child(toggle_sw(on, true))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if this.master_off {
                                    return;
                                }
                                let now = this.installed.iter().find(|m| m.id == pk).and_then(|p| p.members.iter().find(|x| x.id == sw)).map(|x| x.enabled);
                                let args = vec![json!(pk), json!(sw), json!(!now.unwrap_or(true))];
                                this.call("packs:setMemberEnabled", args, cx, |this, r, cx| this.reloaded(r, cx));
                            })),
                    )
                    .child({
                        let m_name = x.name.clone();
                        div()
                            .id(SharedString::from(format!("mx-{key}")))
                            .p_1()
                            .rounded(px(8.))
                            .cursor_pointer()
                            .text_color(faint())
                            .hover(|s| s.text_color(danger())).lit(alpha(danger(), 0.12), None)
                            .child(icon("close", 16.))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                let pk = pk2.clone();
                                let rm = rm.clone();
                                let d = Dialog::confirm(L!("Убрать «{0}» из пака?", m_name), L!("Убрать"), true, move |this, cx| {
                                    this.call("packs:removeMember", vec![json!(pk), json!(rm)], cx, |this, r, cx| {
                                        match r {
                                            Err(e) => this.toast(e, ToastKind::Error, cx),
                                            Ok(v) => {
                                                let msg = if v["removedPack"] == true {
                                                    L!("Пак удалён — в нём не осталось модов")
                                                } else {
                                                    L!("Убрано из пака")
                                                };
                                                this.toast(msg, ToastKind::Info, cx);
                                            }
                                        }
                                        this.load_library(cx);
                                    });
                                });
                                this.open_dialog(d, window, cx);
                            }))
                    })
            }))
    }

    /// Toolbar.tsx CosmeticsHead: the looks' own "select all", their count and a switch for all.
    fn cos_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (_, shown_cos) = self.lib_parts();
        let cos: Vec<String> = shown_cos.iter().map(|&i| self.installed[i].id.clone()).collect();
        let on = if self.master_off { 0 } else { shown_cos.iter().filter(|&&i| self.installed[i].enabled).count() };
        let n = cos.iter().filter(|id| self.lib.sel.contains(*id)).count();
        let count = cos.len();
        let master_off = self.master_off;
        div()
            .mt(px(18.))
            .mb_2()
            .flex()
            .items_center()
            .gap_3()
            .px_1()
            .pb_1()
            .border_b_1()
            .border_color(border())
            .child(
                div()
                    .id("selAllCos")
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .cursor_pointer()
                    .font_family(HEAD)
                    .text_size(px(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(primary())
                    .child(check_box(n > 0 && n == count, n > 0 && n < count))
                    .child(icon("auto_awesome", 16.))
                    .child(L!("Косметика"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let all_on = cos.iter().all(|id| this.lib.sel.contains(id));
                        for id in &cos {
                            if all_on {
                                this.lib.sel.remove(id);
                            } else {
                                this.lib.sel.insert(id.clone());
                            }
                        }
                        cx.notify();
                    })),
            )
            .child(div().mr_auto().text_size(px(11.5)).text_color(faint()).child(format!("{count} {} · {on} {}", plural(count as i64, "вид", "вида", "видов"), L!("вкл"))))
            .child(btn("disableAllCos", Btn::Ghost, Size::Xs, None, L!("Выключить все")).when(master_off || on == 0, |d| d.opacity(0.45)).on_click(cx.listener(|this, _, _, cx| {
                if this.master_off {
                    return;
                }
                let ids: Vec<String> = this.installed.iter().filter(|m| m.cosmetic && m.enabled).map(|m| m.id.clone()).collect();
                if !ids.is_empty() {
                    this.call("mods:setEnabledMany", vec![json!(ids), json!(false)], cx, |this, r, cx| this.reloaded(r, cx));
                }
            })))
            .into_any_element()
    }

    fn ext_head(&self) -> AnyElement {
        let dupes = self.external.iter().filter(|f| f.dup).count();
        let mut intro = L!("Моды, положенные в папку мимо менеджера. «Принять» берёт файл к себе — с превью, переключателем и всем остальным.");
        if dupes > 0 {
            intro = format!(
                "{intro} {dupes} {}.",
                plural(dupes as i64, "из них — копия уже установленного мода", "из них — копии уже установленных модов", "из них — копии уже установленных модов")
            );
        }
        div()
            .mt(px(32.))
            .child(section_h("folder_zip", L!("Внешние файлы в папке модов")))
            .child(div().mb_4().text_size(px(TEXT_SM)).text_color(muted()).child(intro))
            .into_any_element()
    }

    /// Rows.tsx ExternalRow: a file nobody installed, taken in with "Принять".
    fn ext_row(&mut self, i: usize, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let ext_key = format!("ext:{}", self.external[i].key);
        let ext_pic = self.thumb_pic(&ext_key, Want::Ext);
        let pic = self.pic_view(&ext_pic, Some(self.external[i].icon), RADIUS_XS, cx);
        let f: &External = &self.external[i];
        let key = f.key.clone();
        // rows.ts externalRow: a foreign file can carry a name of the user's own too
        let own = (!f.simple).then(|| self.lib.labels.get(&file_label_key(&key)).cloned()).flatten();
        let k5 = key.clone();
        let (k1, k2, k3, k4) = (key.clone(), key.clone(), key.clone(), key.clone());
        let meta = div()
            .flex()
            .flex_wrap()
            .gap(px(10.))
            .text_size(px(11.5))
            .text_color(muted())
            .children(f.file_name.clone().map(|n| div().child(n)))
            .children(f.size.clone().map(|n| div().child(n)))
            .child(div().child(match &own {
                // under the user's own name, the name the app found for the file
                Some(_) if f.file_name.as_ref() != Some(&f.name) => format!("{} · {}", f.name, f.sub),
                _ => f.sub.to_string(),
            }));
        let row = div()
            .id(SharedString::from(format!("ext-row-{key}")))
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(border())
            .bg(surface())
            .lit(surface_hover(), Some(border_strong()))
            .opacity(if !f.enabled { 0.5 } else if f.dup { 0.72 } else { 1. })
            .child(
                div()
                    .w(px(76.))
                    .h(px(47.))
                    .flex_none()
                    .rounded(px(RADIUS_XS))
                    .overflow_hidden()
                    .bg(bg_elev())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(pic),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(own.unwrap_or_else(|| f.name.clone()))
                            .children(f.tags.iter().map(|t| self.pill(t, &key, cx))),
                    )
                    .child(meta),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(!f.simple && !f.own, |d| {
                        d.child(div().id(SharedString::from(format!("ext-sw-{key}"))).child(toggle_sw(f.enabled, false)).on_click(cx.listener(
                            move |this, _, _, cx| {
                                let Some(f) = this.external.iter().find(|f| f.key == k1) else { return };
                                let args = vec![json!(f.key), json!(!f.enabled)];
                                this.call("mods:externalSetEnabled", args, cx, |this, r, cx| this.reloaded(r, cx));
                            },
                        )))
                    })
                    .when_some(f.adopt.clone(), |d, _title| {
                        d.child(btn(SharedString::from(format!("ext-adopt-{key}")), Btn::Primary, Size::Sm, Some("library_add_check"), L!("Принять")).on_click(
                            cx.listener(move |this, _, _, cx| this.adopt_external(&k2, cx)),
                        ))
                    })
                    .when(!f.simple && !f.own, |d| {
                        // Rows.tsx ExternalRow: `.btn.btn-sm.btn-icon` pencil-only button (library.css:243-245)
                        d.child(
                            div()
                                .id(SharedString::from(format!("ext-label-{key}")))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .py(px(5.))
                                .px(px(7.))
                                .rounded_full()
                                .border_1()
                                .border_color(border())
                                .bg(surface())
                                .text_color(text())
                                .cursor_pointer()
                                .lit(surface_hover(), Some(border_strong()))
                                .child(icon("edit", 16.))
                                .on_click(cx.listener(move |this, _, window, cx| this.ask_label_file(k5.clone(), window, cx))),
                        )
                    })
                    .when(f.splittable, |d| {
                        d.child(btn(SharedString::from(format!("ext-split-{key}")), Btn::Plain, Size::Sm, Some("call_split"), L!("Разобрать")).on_click(
                            cx.listener(move |this, _, window, cx| {
                                let Some(f) = this.external.iter().find(|f| f.key == k3) else { return };
                                let (key, name) = (f.key.clone(), f.name.clone());
                                let d = Dialog::confirm(
                                    L!("Разбить «{0}» на отдельные моды по героям? Файл заменится на отдельные управляемые моды.", name),
                                    L!("Разобрать"),
                                    true,
                                    move |this, cx| {
                                        this.call("mods:splitExternal", vec![json!(key)], cx, |this, r, cx| {
                                            if let Err(e) = &r {
                                                this.toast(e.clone(), ToastKind::Error, cx);
                                            }
                                            if let Ok(v) = r {
                                                match v["error"].as_str() {
                                                    Some(e) => this.toast(e.to_string(), ToastKind::Error, cx),
                                                    None => {
                                                        let names: Vec<&str> = v["names"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                                                        this.toast(L!("Разобрано на {0}: {1}", v["count"], names.join(", ")), ToastKind::Ok, cx)
                                                    }
                                                }
                                            }
                                            this.load_library(cx);
                                        });
                                    },
                                );
                                this.open_dialog(d, window, cx);
                            }),
                        ))
                    })
                    .when(!f.simple && !f.own, |d| {
                        d.child(btn(SharedString::from(format!("ext-del-{key}")), Btn::Danger, Size::Sm, None, L!("Удалить")).on_click(cx.listener(
                            move |this, _, window, cx| {
                                let Some(f) = this.external.iter().find(|f| f.key == k4) else { return };
                                let (key, name) = (f.key.clone(), f.name.clone());
                                let d = this.removal_dialog(L!("Удалить файл {0}?", name), &[format!("ext:{key}")], L!("Удалить"), move |this, cx| {
                                    this.call("mods:externalRemove", vec![json!(key)], cx, |this, r, cx| this.reloaded(r, cx));
                                });
                                this.open_dialog(d, window, cx);
                            },
                        )))
                    }),
            );
        div().pb_2().child(row).into_any_element()
    }

    fn adopt_external(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(f) = self.external.iter().find(|f| f.key == key) else { return };
        let (channel, args) = match f.icon {
            "arrow_selector_tool" => ("mods:adoptCursor", vec![serde_json::Value::Null]),
            "text_fields" => ("mods:adoptFont", vec![json!(f.name), serde_json::Value::Null]),
            _ => ("mods:adoptExternal", vec![json!(f.key), serde_json::Value::Null]),
        };
        self.call(channel, args, cx, |this, r, cx| {
            match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(v) => {
                    let name = v["name"].as_str().unwrap_or("");
                    let text = if v["matched"] == false { L!("«{0}» принят", name) } else { L!("«{0}» принят из каталога", name) };
                    this.toast(text, ToastKind::Ok, cx)
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// record-actions.ts deleteRecord: asked first, a pack with everything in it.
    pub fn ask_remove(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.installed.iter().find(|m| m.id == id) else { return };
        let name = m.name.to_string();
        let title = if m.pack { L!("Удалить пак «{0}»?", name) } else { L!("Удалить «{0}»?", name) };
        let ids = [id.clone()];
        let d = self.removal_dialog(title, &ids, L!("Удалить"), move |this, cx| {
            let name = name.clone();
            this.call("mods:remove", vec![json!(id)], cx, move |this, r, cx| {
                match r {
                    Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                    Ok(_) => this.toast(L!("{0} удалён", name), ToastKind::Info, cx),
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                }
                this.load_library(cx);
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// The import buttons: the core opens the dialog and reports what came in (import.ts).
    fn import(&mut self, channel: &'static str, cx: &mut Context<Self>) {
        self.call(channel, vec![], cx, |this, r, cx| this.import_result(r, cx));
    }

    /// Ask for a direct https link to a mod, download it and hand it to `import_result`.
    fn import_url_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lib.import_url_busy {
            return;
        }
        let input = self.prompt_field("https://...".into(), cx);
        input.update(cx, |i, cx| i.set_text("", cx));
        let d = Dialog::prompt(
            L!("Прямая ссылка на мод (.vpk, .zip, .7z, .rar)"),
            input,
            L!("Установить"),
            move |this, url, cx| {
                if this.lib.import_url_busy {
                    return;
                }
                this.lib.import_url_busy = true;
                cx.notify();
                this.call("mods:importUrl", vec![json!(url)], cx, |this, r, cx| {
                    this.lib.import_url_busy = false;
                    this.import_result(r, cx);
                });
            },
        );
        self.open_dialog(d, window, cx);
    }

    /// import.ts: what came in and what did not, the same for the buttons and for dropped files.
    pub fn import_result(&mut self, r: Result<serde_json::Value, String>, cx: &mut Context<Self>) {
        let v = match r {
            Ok(v) => v,
            Err(e) => return self.toast(e, ToastKind::Error, cx),
        };
        if v["cancelled"] == true {
            return;
        }
        if let Some(e) = v["error"].as_str() {
            return self.toast(e.to_string(), ToastKind::Error, cx);
        }
        for e in v["errors"].as_array().into_iter().flatten() {
            self.toast(format!("{}: {}", e["source"].as_str().unwrap_or(""), e["error"].as_str().unwrap_or("")), ToastKind::Error, cx);
        }
        let n = v["imported"].as_array().map_or(0, Vec::len);
        if n > 0 {
            self.toast(L!("Импортировано: {0} {1}", n, plural(n as i64, "мод", "мода", "модов")), ToastKind::Ok, cx);
        }
        self.load_library(cx);
    }

    /// check.ts: what the app looked at so the mods reach the game, line by line.
    fn install_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut lines: Vec<(Level, String)> = vec![];
        let total = self.installed.iter().filter(|m| m.category_id != "tools" && !m.behind_looks).count();
        let enabled = if self.master_off { 0 } else { self.installed.iter().filter(|m| m.category_id != "tools" && !m.behind_looks && m.enabled).count() };
        let (slots, ceil) = self.slots.unwrap_or((0, 0));
        if !self.settings.dota_path_valid {
            lines.push((Level::Bad, L!("Dota 2 не найдена. Укажи папку игры в настройках, иначе моды ставить некуда.")));
        } else {
            lines.push((Level::Ok, L!("Dota 2 найдена")));
            if self.master_off {
                lines.push((Level::Bad, L!("Моды выключены мастер-переключателем внизу справа, игра запустится без них")));
            } else if total == 0 {
                lines.push((Level::Warn, L!("Модов пока нет: поставь что-нибудь из каталога")));
            } else if enabled == 0 {
                lines.push((Level::Bad, L!("Все моды выключены по отдельности")));
            } else {
                lines.push((Level::Ok, L!("Включено модов: {0} из {1}", enabled, total)));
            }
            let b = self.banner_model();
            lines.extend(check_folder_lines(&b.folder, &self.settings.game_lang));
            if b.patch.table_off > 0 {
                lines.push((Level::Bad, L!("Ждут таблицу предметов: {0}. Без неё эффекты и предметы из конструктора не видны", b.patch.table_off)));
            } else if !self.settings.schema_patch {
                lines.push((Level::Ok, L!("Таблица предметов выключена, и ни один мод её не ждёт")));
            } else {
                lines.push((Level::Ok, L!("Таблица предметов на месте")));
            }
            if slots >= 90 {
                lines.push((Level::Warn, L!("Занято слотов: {0} из {1}. Объедини моды в пак, чтобы влезло больше", slots, ceil)));
            } else {
                lines.push((Level::Ok, L!("Занято слотов: {0} из {1}", slots, ceil)));
            }
            // install-check.ts: launch flags, signature, Minify, patcher, repair, conflicts, delisted, stuck, open game
            let delisted = b.delisted.len();
            if let Some(line) = check_no_matchmaking(&b.folder) {
                lines.push(line);
            }
            if b.patch.vanilla_bad {
                lines.push((Level::Bad, L!("Файл игры не совпадает с подписью Dota. Проверь целостность файлов в Steam")));
            }
            if let Some(line) = check_minify(&b.folder) {
                lines.push(line);
            }
            if let Some(f) = &b.patch.foreign {
                lines.push((Level::Warn, L!("В gameinfo прописан другой патчер: {0}", f)));
            }
            if let Some(line) = check_repair(&b.folder) {
                lines.push(line);
            }
            if b.patch.conflicts.is_some() {
                lines.push((Level::Warn, L!("Несколько модов меняют один предмет, в игре виден последний")));
            }
            if delisted > 0 {
                lines.push((Level::Warn, L!("Убраны из каталога: {0}. Если в игре что-то не так, начни с них", delisted)));
            }
            if let Some(line) = check_stuck(&b.folder) {
                lines.push(line);
            }
            if self.dota_running {
                lines.push((Level::Warn, L!("Dota запущена: то, что поменялось сейчас, игра увидит после перезапуска")));
            }
        }
        let advice = if lines.iter().any(|l| l.0 == Level::Bad) {
            L!("Как исправить, написано над списком модов, у каждой причины своя кнопка.")
        } else {
            L!("Приложение причин не видит. Если моды всё равно не видны: закрой Dota полностью и запусти снова, потом выключи половину модов, чтобы найти тот, что мешает. Не помогло: отправь отчёт в Discord.")
        };
        let body = Body::Check {
            icon: "fact_check",
            title: L!("Проверка установки"),
            sub: L!("Что приложение проверило, чтобы моды попали в игру."),
            lines,
            advice,
        };
        let d = Dialog::check(body, L!("Понятно")).with_extra(L!("Отчёт для поддержки"), "bug_report", |this, cx| {
            this.call("diag:export", vec![], cx, |this, r, cx| {
                match r {
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                    Ok(v) => {
                        if let Some(e) = v["error"].as_str() {
                            this.toast(e.to_string(), ToastKind::Error, cx);
                        } else if v["cancelled"] != true {
                            this.toast(L!("Отчёт сохранён и открыт в папке. Перетащи файл в канал поддержки в Discord"), ToastKind::Ok, cx);
                        }
                    }
                }
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// Toolbar.tsx BulkBar: what can be done with the ticked rows, floating over the list.
    fn bulk_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.lib.sel.len();
        if count == 0 {
            return None;
        }
        let records: Vec<&Installed> = self.installed.iter().filter(|m| self.lib.sel.contains(&m.id)).collect();
        let combinable = records.iter().filter(|m| m.packable || m.pack).count();
        let adoptable = records.iter().filter(|m| m.matched).count();
        let members = self.lib.sel.iter().filter(|k| k.contains(member_key_sep())).count();
        // the hero builder's looks have a shuffle of their own (pages/shuffle.rs)
        let taking: Vec<&&Installed> = records.iter().filter(|m| !m.cosmetic && !m.font).collect();
        let whole = taking.len() == count;
        let taken = whole && taking.iter().all(|m| !m.turns.is_empty());
        let can_turn = whole && count >= 2 && !taken;
        let master_off = self.master_off;
        let bar: Stateful<Div> = div()
            .id("bulkBar")
            .absolute()
            // library.css: 60px off the window; the status bar and its grip take 56
            .bottom(px(4.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pl(px(20.))
                    .pr(px(10.))
                    .py(px(8.))
                    .rounded_full()
                    .bg(alpha(surface_solid(), 0.95))
                    .border_1()
                    .border_color(border_strong())
                    .shadow(vec![shadow_of(gpui::rgba(0x05030c99), 0., 14., 44.)])
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .text_size(px(13.))
                            .text_color(muted())
                            .child(div().text_color(primary()).font_weight(FontWeight::BOLD).child(count.to_string()))
                            .child(L!("выбрано")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(btn("bulkEnable", Btn::Plain, Size::Sm, Some("radio_button_checked"), L!("Включить")).when(master_off, |d| d.opacity(0.45)).on_click(
                                cx.listener(|this, _, _, cx| this.bulk_enable(true, cx)),
                            ))
                            .child(btn("bulkDisable", Btn::Plain, Size::Sm, Some("radio_button_unchecked"), L!("Выключить")).when(master_off, |d| d.opacity(0.45)).on_click(
                                cx.listener(|this, _, _, cx| this.bulk_enable(false, cx)),
                            ))
                            .when(combinable >= 2, |d| {
                                d.child(btn("bulkCombine", Btn::Primary, Size::Sm, Some("merge"), L!("Объединить в пак")).on_click(cx.listener(|this, _, window, cx| this.combine(window, cx))))
                            })
                            .when(can_turn, |d| {
                                d.child(btn("bulkTurns", Btn::Plain, Size::Sm, Some("shuffle"), L!("Чередовать")).on_click(cx.listener(|this, _, _, cx| this.bulk_turns(true, cx))))
                            })
                            .when(taken, |d| {
                                d.child(btn("bulkTurnsOff", Btn::Plain, Size::Sm, Some("shuffle"), L!("Не чередовать")).on_click(cx.listener(|this, _, _, cx| this.bulk_turns(false, cx))))
                            })
                            .when(members > 0, |d| {
                                d.child(btn("bulkExtract", Btn::Plain, Size::Sm, Some("unarchive"), L!("Вытащить из пака")).on_click(cx.listener(|this, _, _, cx| this.extract(cx))))
                            })
                            .when(adoptable > 0, |d| {
                                d.child(btn("bulkAdopt", Btn::Plain, Size::Sm, Some("library_add_check"), L!("Привязать")).on_click(cx.listener(|this, _, _, cx| {
                                    let ids: Vec<String> = this.installed.iter().filter(|m| m.matched && this.lib.sel.contains(&m.id)).map(|m| m.id.clone()).collect();
                                    this.lib.sel.clear();
                                    this.adopt_ticked_step(ids, 0, cx);
                                })))
                            })
                            .child(btn("bulkRemove", Btn::Danger, Size::Sm, Some("delete"), L!("Удалить")).on_click(cx.listener(|this, _, window, cx| this.remove_ticked(window, cx)))),
                    )
                    .child(
                        div()
                            .id("bulkClear")
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(surface())
                            .text_color(muted())
                            .cursor_pointer()
                            .hover(|s| s.text_color(text())).lit(surface_hover(), None)
                            .child(icon("close", 18.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.lib.sel.clear();
                                cx.notify();
                            })),
                    ),
            );
        Some(bar.into_any_element())
    }

    fn adopt_ticked_step(&mut self, mut ids: Vec<String>, done: usize, cx: &mut Context<Self>) {
        if ids.is_empty() {
            if done > 0 {
                self.toast(L!("Привязано: {0}", done), ToastKind::Ok, cx);
            }
            self.load_library(cx);
            return;
        }
        let id = ids.remove(0);
        self.call("mods:adoptMod", vec![json!(id), serde_json::Value::Null], cx, move |this, r, cx| {
            let next = match r {
                Err(e) => {
                    this.toast(e, ToastKind::Error, cx);
                    done
                }
                Ok(_) => done + 1,
            };
            this.adopt_ticked_step(ids, next, cx);
        });
    }

    /// actions.ts setTicked: the ticked ones, mods and mods inside packs alike, run sequentially so
    /// single-slot mutual exclusion (cursors, backgrounds, cosmetics) and errors are respected.
    fn bulk_enable(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.master_off {
            return;
        }
        let mut jobs: Vec<(&'static str, Vec<serde_json::Value>)> = vec![];
        for k in &self.lib.sel {
            if let Some((p, x)) = k.split_once(member_key_sep()) {
                jobs.push(("packs:setMemberEnabled", vec![json!(p), json!(x), json!(on)]));
            } else if let Some(m) = self.installed.iter().find(|m| &m.id == k)
                && !m.font
            {
                jobs.push(("mods:setEnabled", vec![json!(k), json!(on)]));
            }
        }
        if jobs.is_empty() {
            return;
        }
        self.bulk_enable_step(jobs, on, 0, None, cx);
    }

    /// The ticked mods take turns from now on, or stop: one of them is on at a time, and a close of
    /// Dota puts another on (owner_turns.rs).
    fn bulk_turns(&mut self, on: bool, cx: &mut Context<Self>) {
        let ids: Vec<&String> = self.installed.iter().filter(|m| self.lib.sel.contains(&m.id)).map(|m| &m.id).collect();
        let channel = if on { "turns:set" } else { "turns:drop" };
        self.call(channel, vec![json!(ids)], cx, move |this, r, cx| {
            match r {
                Ok(_) => {
                    let done = if on {
                        L!("Моды чередуются: включён один, после каждого закрытия Доты другой")
                    } else {
                        L!("Моды больше не чередуются")
                    };
                    this.toast(done, ToastKind::Ok, cx);
                    this.lib.sel.clear();
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    fn bulk_enable_step(
        &mut self,
        mut jobs: Vec<(&'static str, Vec<serde_json::Value>)>,
        on: bool,
        ok_count: usize,
        first_err: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if jobs.is_empty() {
            if let Some(e) = first_err {
                self.toast(e, ToastKind::Error, cx);
            } else if ok_count > 0 {
                self.toast(if on { L!("Включено") } else { L!("Выключено") }, ToastKind::Ok, cx);
            }
            self.load_library(cx);
            return;
        }
        let (channel, args) = jobs.remove(0);
        self.call(channel, args, cx, move |this, r, cx| {
            let (ok_count, first_err) = match r {
                Ok(_) => (ok_count + 1, first_err),
                Err(e) => (ok_count, first_err.or(Some(e))),
            };
            this.bulk_enable_step(jobs, on, ok_count, first_err, cx);
        });
    }

    /// combineSelection: a name asked for, then the ticked mods made into one pack.
    pub(crate) fn combine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.installed.iter().filter(|m| self.lib.sel.contains(&m.id) && (m.packable || m.pack)).map(|m| m.id.clone()).collect();
        let existing = self.installed.iter().find(|m| m.pack && ids.contains(&m.id)).map(|m| m.name.to_string());
        let input = self.prompt_field(String::new(), cx);
        input.update(cx, |i, cx| i.set_text(existing.as_deref().unwrap_or(""), cx));
        let text = if existing.is_some() { L!("Название объединённого пака:") } else { L!("Название пака:") };
        let d = Dialog::prompt(text, input, L!("Объединить"), move |this, name, cx| {
            this.call("packs:combine", vec![json!({ "name": name, "modIds": ids })], cx, |this, r, cx| {
                match r {
                    Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                    Ok(v) => {
                        this.lib.sel.clear();
                        let n = v["pack"]["members"].as_array().map_or(0, Vec::len);
                        this.toast(L!("Пак «{0}»: {1} {2}", v["pack"]["name"].as_str().unwrap_or(""), n, plural(n as i64, "мод", "мода", "модов")), ToastKind::Ok, cx);
                    }
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                }
                this.load_library(cx);
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// The ticked members out of their packs, each pack in one call, sequentially.
    fn extract(&mut self, cx: &mut Context<Self>) {
        let mut by_pack: Vec<(String, Vec<String>)> = vec![];
        for k in self.lib.sel.iter().filter(|k| k.contains(member_key_sep())) {
            let (pack, member) = k.split_once(member_key_sep()).unwrap_or_default();
            match by_pack.iter_mut().find(|(p, _)| p == pack) {
                Some((_, l)) => l.push(member.to_string()),
                None => by_pack.push((pack.to_string(), vec![member.to_string()])),
            }
        }
        self.lib.sel.retain(|k| !k.contains(member_key_sep()));
        if !by_pack.is_empty() {
            self.extract_step(by_pack, 0, cx);
        }
    }

    fn extract_step(&mut self, mut by_pack: Vec<(String, Vec<String>)>, extracted: usize, cx: &mut Context<Self>) {
        if by_pack.is_empty() {
            if extracted > 0 {
                self.toast(L!("Вытащено из пака: {0}", extracted), ToastKind::Ok, cx);
            }
            self.load_library(cx);
            return;
        }
        let (pack, members) = by_pack.remove(0);
        self.call("packs:extractMembers", vec![json!(pack), json!(members)], cx, move |this, r, cx| {
            let next = match r {
                Err(e) => {
                    this.toast(e, ToastKind::Error, cx);
                    extracted
                }
                Ok(v) => extracted + v["extracted"].as_array().map_or(0, Vec::len),
            };
            this.extract_step(by_pack, next, cx);
        });
    }

    pub(crate) fn remove_ticked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys: Vec<String> = self.lib.sel.iter().cloned().collect();
        if keys.is_empty() {
            return;
        }
        let n = keys.len();
        // actions.ts removeTicked: the same question the bulk bar asks
        // in the order of the list, not of the ticks' set
        let mut shown = keys.clone();
        let at = |k: &str| self.installed.iter().position(|r| r.id == k.split(member_key_sep()).next().unwrap_or(k));
        shown.sort_by_key(|k| (at(k), k.clone()));
        let title = match self.installed.iter().find(|r| n == 1 && r.id == keys[0]) {
            Some(r) if r.pack => L!("Удалить пак «{0}»?", r.name),
            Some(r) => L!("Удалить «{0}»?", r.name),
            None => L!("Удалить выбранное ({0})?", n),
        };
        let d = self.removal_dialog(title, &shown, L!("Удалить"), move |this, cx| {
            this.lib.sel.clear();
            let mods: Vec<String> = keys.iter().filter(|k| !k.contains(member_key_sep())).cloned().collect();
            // members of a pack that is itself being deleted leave with the pack
            let members: Vec<(String, String)> = keys
                .iter()
                .filter_map(|k| k.split_once(member_key_sep()))
                .filter(|(p, _)| !mods.iter().any(|m| m == p))
                .map(|(p, x)| (p.to_string(), x.to_string()))
                .collect();
            this.remove_ticked_step(members, mods, false, cx);
        });
        self.open_dialog(d, window, cx);
    }

    fn remove_ticked_step(&mut self, mut members: Vec<(String, String)>, mods: Vec<String>, had_err: bool, cx: &mut Context<Self>) {
        if let Some((p, x)) = (!members.is_empty()).then(|| members.remove(0)) {
            self.call("packs:removeMember", vec![json!(p), json!(x)], cx, move |this, r, cx| {
                let err = match r {
                    Err(e) => {
                        this.toast(e, ToastKind::Error, cx);
                        true
                    }
                    Ok(_) => had_err,
                };
                this.remove_ticked_step(members, mods, err, cx);
            });
            return;
        }
        if !mods.is_empty() {
            self.call("mods:removeMany", vec![json!(mods)], cx, move |this, r, cx| {
                match r {
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                    Ok(v) => {
                        if let Some(e) = v["errors"].as_array().and_then(|a| a.first()).and_then(|e| e.as_str()) {
                            this.toast(e.to_string(), ToastKind::Error, cx);
                        } else if !had_err {
                            this.toast(L!("Удалено"), ToastKind::Ok, cx);
                        }
                    }
                }
                this.load_library(cx);
            });
        } else {
            if !had_err {
                self.toast(L!("Удалено"), ToastKind::Ok, cx);
            }
            self.load_library(cx);
        }
    }

    /// Enable all / Disable all over the mods (not the looks: one per slot can be live).
    fn set_all(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.master_off {
            return;
        }
        let ids: Vec<&str> = self.installed.iter().filter(|m| m.category_id != "tools" && !m.behind_looks && !m.cosmetic && !m.font).map(|m| m.id.as_str()).collect();
        let args = vec![json!(ids), json!(on)];
        self.call("mods:setEnabledMany", args, cx, |this, r, cx| this.reloaded(r, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reward_size_formats_kb_under_one_mb_and_whole_mb_above() {
        assert_eq!(fmt_reward_size(512.), format!("1 {}", L!("КБ")));
        assert_eq!(fmt_reward_size(450. * 1024.), format!("450 {}", L!("КБ")));
        assert_eq!(fmt_reward_size(3.6 * 1024. * 1024.), format!("4 {}", L!("МБ")));
    }
}
