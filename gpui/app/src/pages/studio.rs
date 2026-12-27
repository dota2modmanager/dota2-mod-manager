//! The Workshop (renderer/studio/StudioScreen.tsx, views/studio.ts, styles/studio.css): the tools
//! the app builds out of the user's own game, grouped by what in the game they change. A tile is
//! the glyph, the name, one line on what it does and the green status of what is on now, with "New" on
//! it until it has been opened once.
//! The windows open through one enum (StudioTool) and one match (`studio_body`): a new window is
//! one variant and one line there.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{div, img, prelude::*, px, AnyElement, Context, Div, Entity, FontWeight, Image, ObjectFit, SharedString, Window};
use serde_json::Value;

use super::catalog::LeadCard;
use super::ed_ability_texts::AbilityTextsUi;
use super::ed_cursor::CursorUi;
use super::ed_effects::EffectsUi;
use super::ed_hud::HudUi;
use super::ed_icons::IconsUi;
use super::ed_portraits::PortraitsUi;
use super::ed_sounds::SoundsUi;
use super::lib_data::BuiltBy;
use super::map_window::{MapKind, MapUi};
use super::profile::grid_cols_fill;
use super::studio_arcana::ArcanaUi;
use super::studio_background::BackgroundUi;
use super::studio_grids::GridUi;
use super::studio_match::{looks_on, plus_on, wards_on, MatchUi};
use super::studio_music::MusicUi;
use super::studio_rank::RankUi;
use super::widgets::{btn, framed, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::i18n;
use crate::icons::icon;
use crate::motion::{CardIn, Enters};
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{L, Page, Shell};

/// A window the Workshop opens. One variant here, one line in `studio_body`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StudioTool {
    Match,
    Grids,
    Rank,
    Background,
    Music,
    Effects,
    Hud,
    Icons,
    AbilityTexts,
    Cursor,
    Portraits,
    Sounds,
    /// Своя карта (map_window.rs)
    Map,
    /// Оптимизация (map_window.rs)
    Optimize,
    /// an item colour window, by the set it builds (studio_arcana.rs)
    Arcana(&'static str),
}

/// How tall the head of a tool's window is, with the frame around the window.
const HEAD_H: f32 = 76.;

impl StudioTool {
    /// The icon the tool wears on its card, on the head of its window too.
    pub(super) fn icon(self) -> &'static str {
        match self {
            StudioTool::Match => "groups",
            StudioTool::Grids => "grid_view",
            StudioTool::Rank => "military_tech",
            StudioTool::Background => "wallpaper",
            StudioTool::Music => "library_music",
            StudioTool::Effects => "auto_awesome",
            StudioTool::Hud => "dashboard_customize",
            StudioTool::Icons => "imagesmode",
            StudioTool::AbilityTexts => "text_fields",
            StudioTool::Cursor => "arrow_selector_tool",
            StudioTool::Portraits => "portrait",
            StudioTool::Sounds => "graphic_eq",
            StudioTool::Map => "landscape",
            StudioTool::Optimize => "speed",
            StudioTool::Arcana(_) => "palette",
        }
    }
}

/// Everything the Workshop remembers between draws, in one place (one field in Shell).
#[derive(Default)]
pub struct StudioState {
    pub tool: Option<StudioTool>,
    loaded: bool,
    /// settings:get whole, as the match windows read and write it (studio-options.ts save)
    pub settings: Value,
    pub match_ui: MatchUi,
    pub grid: GridUi,
    pub rank: RankUi,
    pub bg: BackgroundUi,
    pub music: MusicUi,
    pub arcana: ArcanaUi,
    pub fx: EffectsUi,
    pub hud: HudUi,
    pub icons: IconsUi,
    pub ability_texts: AbilityTextsUi,
    pub cursor: CursorUi,
    pub portraits: PortraitsUi,
    pub sounds: SoundsUi,
    pub map: super::map_window::MapUi,
    /// what the tiles say is on now
    pub grid_state: Option<Value>,
    pub bg_state: Option<Value>,
    pub music_state: Option<Value>,
    pub rank_state: Option<Value>,
    pub hud_state: Option<Value>,
    pub portraits_state: Option<Value>,
    /// arcana:state's available sets, one tile each (views/catalog/arcana.ts arcanaLeads)
    pub arcanas: Vec<Value>,
}

/// Between the tiles.
const GAP: f32 = 12.;
/// Round them, over and under.
const EDGE: f32 = 20.;
/// How much taller the first row is.
const FIRST: f32 = 1.35;
/// The tiles two columns wide.
const WIDE: [&str; 1] = ["map-make"];

/// What a tile does when pressed (views/studio.ts open).
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Tool(StudioTool),
    /// Конструктор героев: the builder in Items
    Items,
    /// Перекраска героя: a hero's window there, with its button
    Paint,
    /// Поставить свой VPK: My mods, its import started
    Import,
    /// Мод с помощью ИИ: the site's guide
    Ai,
    /// Кабинет автора: the author's desk
    Creator,
}

struct Tile {
    id: &'static str,
    ic: &'static str,
    title: String,
    text: String,
    status: Option<String>,
    open: Open,
}

fn tile(id: &'static str, ic: &'static str, title: String, text: String, status: Option<String>, open: Open) -> Tile {
    Tile { id, ic, title, text, status, open }
}

/// views/studio.ts aiGuide: the guide in the window's language.
fn ai_guide() -> &'static str {
    if i18n::lang() == i18n::Lang::Ru {
        "https://dota2modmanager.com/ru/docs/ai-mods/"
    } else {
        "https://dota2modmanager.com/docs/ai-mods/"
    }
}

impl Shell {
    /// Load Workshop states lazily once (used by both the Workshop tab and catalog lead cards).
    pub(super) fn studio_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.studio.loaded {
            self.studio_load(cx);
        }
    }

    /// views/studio.ts groups(): read what the tiles say is on now.
    fn studio_load(&mut self, cx: &mut Context<Self>) {
        self.studio.loaded = true;
        self.call("settings:get", vec![], cx, |this, r, cx| match r {
            Ok(v) => this.studio.settings = v,
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        self.call("grid:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => this.studio.grid_state = Some(v),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        self.call("background:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => this.studio.bg_state = Some(v),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        self.call("music:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => this.studio.music_state = Some(v),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        self.call("rank:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => this.studio.rank_state = Some(v),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        self.studio_rank_pictures(cx);
        self.call("hud:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.studio.hud_state = Some(v);
            }
        });
        self.call("portraits:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.studio.portraits_state = Some(v);
            }
        });
        self.call("arcana:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                this.studio.arcanas = v["arcanas"].as_array().cloned().unwrap_or_default().into_iter().filter(|a| a["available"] == true).collect();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// The tiles in their order: four columns, and the one of [`WIDE`] takes two, so every row is full.
    fn studio_tiles(&self) -> Vec<Tile> {
        let s = &self.studio.settings;
        let there = |v: &Option<Value>| v.as_ref().is_some_and(|v| !v["installed"].is_null());
        let songs = self.studio.music_state.as_ref().filter(|v| v["installed"] == true).map(|v| v["songs"].as_array().map_or(0, Vec::len)).unwrap_or(0);
        let sounds_on = self.lib.extras.values().filter(|e| matches!(e.built_by, Some(BuiltBy::Sounds(_)))).count();
        let icons_on = self.lib.extras.values().filter(|e| matches!(e.built_by, Some(BuiltBy::Icons(_)))).count();
        let texts_on =
            self.lib.extras.values().any(|e| matches!(e.built_by, Some(BuiltBy::Tool(StudioTool::AbilityTexts))));
        let portraits_on =
            self.studio.portraits_state.as_ref().and_then(|v| v["own"].as_object()).map_or(0, |o| o.len());
        let hud_changed = self
            .studio
            .hud_state
            .as_ref()
            .filter(|v| v["installed"].is_object())
            .map(|v| v["installed"]["parts"].as_array().map_or(2, Vec::len));
        let cursor_on = self.lib.extras.values().any(|e| matches!(e.built_by, Some(BuiltBy::Tool(StudioTool::Cursor))));
        let map_on = self.lib.extras.values().any(|e| e.on && e.of_map);
        let lighter = self.lib.extras.values().any(|e| e.on && e.built_by == Some(BuiltBy::Tool(StudioTool::Optimize)));
        let effects_on = self.lib.extras.values().filter(|e| e.on && e.of_effect).count();
        let grids_on = self.studio.grid_state.as_ref().is_some_and(|v| v["kinds"].as_array().is_some_and(|k| !k.is_empty()));
        vec![
            tile(
                "map-make",
                "landscape",
                L!("Своя карта"),
                L!("Ландшафт, погода, деревья и башни"),
                map_on.then(|| L!("Стоит")),
                Open::Tool(StudioTool::Map),
            ),
            tile(
                "decor",
                "speed",
                L!("Оптимизация карты"),
                L!("Убери с карты лишнее ради FPS"),
                lighter.then(|| L!("Стоит")),
                Open::Tool(StudioTool::Optimize),
            ),
            tile(
                "portraits",
                "portrait",
                L!("Портреты героев"),
                L!("Своя картинка или ролик в выборе героя"),
                (portraits_on > 0).then(|| L!("Героев со своими портретами: {0}", portraits_on)),
                Open::Tool(StudioTool::Portraits),
            ),
            tile(
                "ability-icons",
                "imagesmode",
                L!("Иконки способностей"),
                L!("Возьми иконки от арканы, стиля или набора"),
                (icons_on > 0).then(|| L!("Героев со своими иконками: {0}", icons_on)),
                Open::Tool(StudioTool::Icons),
            ),
            tile(
                "ability-texts",
                "text_fields",
                L!("Тексты способностей"),
                L!("Свои названия и описания"),
                texts_on.then(|| L!("Стоит")),
                Open::Tool(StudioTool::AbilityTexts),
            ),
            tile(
                "sounds",
                "graphic_eq",
                L!("Свои звуки"),
                L!("Способности, пинги, руны, найденный матч"),
                (sounds_on > 0).then(|| L!("Героев со своими звуками: {0}", sounds_on)),
                Open::Tool(StudioTool::Sounds),
            ),
            tile(
                "music",
                "library_music",
                L!("Своя музыка"),
                L!("Твои песни в меню, в матче и в драках"),
                (songs > 0).then(|| L!("Песен: {0}", songs)),
                Open::Tool(StudioTool::Music),
            ),
            tile(
                "background",
                "wallpaper",
                L!("Фон главного меню"),
                L!("Картинка, GIF или видео"),
                there(&self.studio.bg_state).then(|| L!("Стоит")),
                Open::Tool(StudioTool::Background),
            ),
            tile(
                "hud",
                "dashboard_customize",
                L!("Редактор интерфейса"),
                L!("Двигай, крась и убирай панели в матче"),
                hud_changed.map(|n| L!("Панелей изменено: {0}", n)),
                Open::Tool(StudioTool::Hud),
            ),
            tile(
                "cursor",
                "arrow_selector_tool",
                L!("Свой курсор"),
                L!("Из игры или своей картинкой"),
                cursor_on.then(|| L!("Стоит")),
                Open::Tool(StudioTool::Cursor),
            ),
            tile(
                "rank",
                "military_tech",
                L!("Ранг и уровни героев"),
                L!("Любая медаль, видишь только ты"),
                there(&self.studio.rank_state).then(|| L!("Стоит")),
                Open::Tool(StudioTool::Rank),
            ),
            tile(
                "grids",
                "grid_view",
                L!("Сетки героев"),
                L!("Герои по проценту побед и частоте пиков"),
                grids_on.then(|| L!("Включено")),
                Open::Tool(StudioTool::Grids),
            ),
            tile(
                "match",
                "groups",
                L!("Что видно в матче"),
                L!("Вид героев, варды, Dota Plus и смайлики"),
                (looks_on(s) || wards_on(s) || plus_on(s)).then(|| L!("Включено")),
                Open::Tool(StudioTool::Match),
            ),
            tile(
                "effects",
                "auto_awesome",
                L!("Редактор эффектов"),
                L!("Цвет, размер и скорость любого эффекта"),
                (effects_on > 0).then(|| L!("Эффектов изменено: {0}", effects_on)),
                Open::Tool(StudioTool::Effects),
            ),
            tile(
                "creator",
                "edit_note",
                L!("Кабинет автора"),
                L!("Собери мод и отправь его в каталог"),
                None,
                Open::Creator,
            ),
        ]
    }

    /// What stands elsewhere and has no tile here (Items, My mods, the site): a search in the catalog
    /// still leads to it.
    fn studio_elsewhere(&self) -> Vec<Tile> {
        let painted = self.lib.extras.values().filter(|e| e.on && matches!(e.built_by, Some(BuiltBy::Paint(_)))).count();
        vec![
            tile("builder", "checkroom", L!("Конструктор героев"), L!("Любой предмет из игры на любого героя: наборы, арканы, персоны, стили и эффекты."), None, Open::Items),
            tile("paint", "format_paint", L!("Перекраска героя"), L!("Тело, оружие и эффекты в свои цвета, по частям. Открой героя в «Предметах» и нажми «Перекрасить»."), (painted > 0).then(|| L!("Героев перекрашено: {0}", painted)), Open::Paint),
            tile("import", "upload_file", L!("Поставить свой VPK"), L!("Из файла, архива или папки"), None, Open::Import),
            tile("ai", "auto_awesome", L!("Мод с помощью ИИ"), L!("Опиши словами. Пошаговый гайд на сайте"), None, Open::Ai),
        ]
    }

    pub fn studio_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.studio.loaded {
            self.studio_load(cx);
        }
        let seen = window.viewport_size();
        let content_w = (f32::from(seen.width) - 52.).max(300.);
        // the whole Workshop on one screen, whatever the window: it never scrolls
        let room = f32::from(seen.height) - crate::panels::top_h() - crate::panels::bottom_h() - 2. * EDGE - 3. * GAP;
        let unit = (room / (3. + FIRST)).max(60.);
        let mut rows: Vec<Vec<AnyElement>> = vec![vec![]];
        let mut taken = 0;
        for (i, t) in self.studio_tiles().into_iter().enumerate() {
            let span = if WIDE.contains(&t.id) { 2 } else { 1 };
            if taken + span > 4 {
                rows.push(vec![]);
                taken = 0;
            }
            taken += span;
            let w = (content_w - 3. * GAP) / 4. * span as f32 + GAP * (span - 1) as f32;
            let h = if rows.len() == 1 { unit * FIRST } else { unit };
            let tile = self.studio_tile(t, i, w.floor(), h.floor(), cx);
            rows.last_mut().expect("begun above").push(tile);
        }
        div()
            .id("studio")
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .px(px(26.))
            .pt(px(EDGE))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(rows.into_iter().map(|r| div().flex_none().flex().gap(px(GAP)).children(r)))
    }

    /// A tile is its picture with the name on it; under the pointer it says in a line what it does.
    fn studio_tile(&mut self, t: Tile, i: usize, w: f32, h: f32, cx: &mut Context<Self>) -> AnyElement {
        let (tile, open) = (t.id, t.open);
        let on = t.status.is_some();
        let fresh = self.kept.studio_is_new(tile);
        let key = format!("studio-{tile}");
        let hot = crate::feel::hot(&key);
        let scene = self.studio_scene(tile, w - 2., h - 2., hot, cx);
        let dark = gpui::rgb(0x050609);
        div()
            .id(SharedString::from(key.clone()))
            .enters(CardIn { dur_ms: 350., most: 14, ..self.cards_in() }, i)
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(mix(alpha(white(), 0.75), hot, if on { alpha(installed(), 0.45) } else { border() }))
            .cursor_pointer()
            .on_hover(cx.listener(move |_, over: &bool, _, cx| {
                crate::feel::over(&key, *over);
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.studio_press(tile, open, cx)))
            .child(scene)
            .child(
                div().absolute().left_0().right_0().bottom_0().h(px(super::studio_scene::foot(h) + 8. + 40. * hot)).rounded_b(px(RADIUS_MD - 1.)).bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(alpha(dark, 0.), 0.),
                    gpui::linear_color_stop(alpha(dark, 0.94), 0.6),
                )),
            )
            .child(
                div()
                    .absolute()
                    .left(px(14.))
                    .right(px(14.))
                    .bottom(px((super::studio_scene::foot(h) - 20.) / 2.))
                    .flex()
                    .flex_col()
                    .text_color(white())
                    .child(div().font_family(HEAD).font_weight(FontWeight::BOLD).text_size(px(if w < 260. { TEXT_BASE } else { TEXT_MD })).line_height(gpui::relative(1.2)).child(t.title))
                    .child(
                        div().h(px(20. * hot)).overflow_hidden().opacity(hot).child(
                            div().pt(px(3.)).text_size(px(TEXT_SM)).line_height(px(17.)).text_color(alpha(white(), 0.78)).whitespace_nowrap().text_ellipsis().overflow_hidden().child(t.text),
                        ),
                    ),
            )
            .when(fresh, |d| d.child(super::widgets::new_tag().absolute().top(px(10.)).left(px(10.))))
            .when_some(t.status, |d, s| {
                d.child(
                    div()
                        .absolute()
                        .top(px(10.))
                        .right(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(9.))
                        .h(px(22.))
                        .rounded_full()
                        .bg(alpha(dark, 0.78))
                        .text_size(px(TEXT_XS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(white())
                        .child(div().size(px(6.)).flex_none().rounded_full().bg(installed()))
                        .child(s),
                )
            })
            .into_any_element()
    }

    fn studio_press(&mut self, tile: &'static str, open: Open, cx: &mut Context<Self>) {
        self.kept.studio_mark(tile);
        self.studio_new = self.kept.studio_dot();
        match open {
            Open::Tool(tool) => self.studio_open(tool, cx),
            Open::Items => self.open_builder(cx),
            Open::Paint => self.studio_paint(cx),
            Open::Import => {
                // views/studio.ts importVpk: the library, its import button pressed
                self.go(Page::MyMods, cx);
                self.call("mods:importDialog", vec![], cx, |this, r, cx| this.import_result(r, cx));
            }
            Open::Ai => self.open_external(ai_guide(), cx),
            Open::Creator => self.open_creator(None, cx),
        }
    }

    /// The Workshop's tiles a catalog search names, as lead cards (search_tools.rs).
    pub(super) fn studio_leads(&self, query: &str) -> Vec<LeadCard> {
        let ids = super::search_tools::tools_for(query);
        if ids.is_empty() {
            return vec![];
        }
        let tiles = self.studio_tiles().into_iter().chain(self.studio_elsewhere());
        tiles
            .filter(|t| ids.contains(&t.id))
            .map(|t| LeadCard::Studio { id: t.id, ic: t.ic, title: t.title, installed: t.status.is_some(), text: t.status.unwrap_or(t.text) })
            .collect()
    }

    /// A lead card out of [`Self::studio_leads`] pressed: what its tile does.
    pub(super) fn studio_press_lead(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let open = self.studio_tiles().into_iter().chain(self.studio_elsewhere()).find(|t| t.id == id).map(|t| t.open);
        if let Some(open) = open {
            self.studio_press(id, open, cx);
        }
    }

    /// A tile pressed: the window over the page. The match windows read the settings again first
    /// (studio-options.ts openMatchOptions).
    pub fn studio_open(&mut self, tool: StudioTool, cx: &mut Context<Self>) {
        if let StudioTool::Arcana(set) = tool {
            if !self.open_gems(set, cx) {
                self.arcana_window(set, None, cx);
            }
            return;
        }
        self.studio.tool = Some(tool);
        match tool {
            StudioTool::Grids => self.studio.grid = Default::default(),
            StudioTool::Rank => self.studio.rank = Default::default(),
            StudioTool::Background => self.studio.bg.reset(),
            StudioTool::Music => self.studio.music.reset(),
            StudioTool::Effects => self.studio.fx = Default::default(),
            StudioTool::Hud => self.studio.hud = Default::default(),
            StudioTool::Icons => self.studio.icons = Default::default(),
            StudioTool::AbilityTexts => self.studio.ability_texts = Default::default(),
            StudioTool::Cursor => self.studio.cursor.reset(),
            StudioTool::Portraits => self.studio.portraits = Default::default(),
            StudioTool::Sounds => self.studio.sounds = Default::default(),
            StudioTool::Map => self.studio.map = MapUi::new(MapKind::Map),
            StudioTool::Optimize => self.studio.map = MapUi::new(MapKind::Optimize),
            _ => {}
        }
        if tool == StudioTool::Match {
            self.studio.match_ui.refresh = true;
        }
        cx.notify();
    }

    /// My mods' menu: the window that built the mod, over the list. The Workshop may not have been
    /// looked at yet, and the windows take what they know from its first reading.
    pub(super) fn studio_from_library(&mut self, by: BuiltBy, cx: &mut Context<Self>) {
        if !self.studio.loaded {
            self.studio_load(cx);
        }
        match by {
            BuiltBy::Arcana(set, colour) => {
                if !self.open_gems(set, cx) {
                    self.arcana_window(set, colour, cx);
                }
            }
            BuiltBy::Paint(hero) => {
                // the window needs the hero's name and what is worn: read again, then it opens
                self.paint.open_on_load = Some(hero);
                self.load_items(cx);
            }
            BuiltBy::Sounds(hero) => {
                self.studio_open(StudioTool::Sounds, cx);
                self.sounds_hero(hero, cx);
            }
            BuiltBy::Icons(hero) => {
                self.studio_open(StudioTool::Icons, cx);
                self.icons_hero(hero, cx);
            }
            BuiltBy::Tool(tool) => self.studio_open(tool, cx),
        }
    }

    /// The colours in a window of their own, for a game whose items could not be read.
    pub(super) fn arcana_window(&mut self, set: &'static str, colour: Option<[u8; 3]>, cx: &mut Context<Self>) {
        self.studio.tool = Some(StudioTool::Arcana(set));
        self.studio_arcana_open(set, colour, cx);
    }

    /// views/studio.ts goPaint: the first hero's window in Items, where the recolour starts.
    fn studio_paint(&mut self, cx: &mut Context<Self>) {
        self.open_builder(cx);
        let first = self.items.as_ref().and_then(|d| d.heroes.iter().min_by_key(|h| h.label.to_lowercase())).map(|h| h.id.to_string());
        if let Some(hero) = first {
            self.open_hero(hero, cx);
        }
    }

    pub fn studio_close(&mut self, cx: &mut Context<Self>) {
        if self.studio.tool == Some(StudioTool::Music) {
            crate::sound::stop();
        }
        self.studio.tool = None;
        self.items_ui.held = None;
        cx.notify();
    }

    /// The window over the page, or nothing. One match dispatches every window: a new tool is one
    /// line here and one in `studio_body`. Widths match modal.css / catalog.css / cursor-maker.css /
    /// portraits.css.
    pub fn studio_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tool = self.studio.tool?;
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let modal_w = match tool {
            StudioTool::Cursor | StudioTool::Portraits | StudioTool::Map | StudioTool::Optimize => (vw * 0.94).min(1180.),
            StudioTool::Hud | StudioTool::Effects => (vw * 0.94).min(1120.),
            _ => (vw * 0.92).min(860.),
        }
        .max(320.);
        let max_h = (vh * 0.88).max(320.);
        let fixed_h = matches!(tool, StudioTool::Cursor | StudioTool::Map | StudioTool::Optimize);
        let (title, sub, top_media, body) = self.studio_body(tool, modal_w, max_h, window, cx);
        let close_btn = div()
            .id("studioClose")
            .size(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(gpui::rgba(0x0a0a1099))
            .border_1()
            .border_color(border())
            .text_color(muted())
            .cursor_pointer()
            .hover(|s| s.text_color(white()))
            .lit(alpha(danger(), 0.85), None)
            .child(icon("close", 18.))
            .on_click(cx.listener(|this, _, _, cx| this.studio_close(cx)));
        let round = px(RADIUS_LG - 2.);
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().font_family(HEAD).text_size(px(21.)).line_height(px(26.)).font_weight(FontWeight::EXTRA_BOLD).child(title.clone()))
            .when(!sub.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(px(17.)).child(sub)));
        let mut parts: Vec<AnyElement> = vec![];
        let body = match top_media {
            // the picture is the head, and the words under it go with the body
            Some(media) => {
                parts.push(div().relative().flex_none().w_full().rounded_t(round).overflow_hidden().child(media).child(close_btn.absolute().top(px(12.)).right(px(12.))).into_any_element());
                div().flex().flex_col().gap(px(13.)).child(words.flex_none()).child(body).into_any_element()
            }
            None => {
                parts.push(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .px(px(20.))
                        .py(px(13.))
                        .rounded_t(round)
                        .border_b_1()
                        .border_color(alpha(primary(), 0.25))
                        .bg(gpui::linear_gradient(100., gpui::linear_color_stop(alpha(primary(), 0.22), 0.), gpui::linear_color_stop(alpha(accent(), 0.04), 1.)))
                        .child(super::widgets::tile(tool.icon(), 44., primary()))
                        .child(words)
                        .child(close_btn)
                        .into_any_element(),
                );
                body
            }
        };
        parts.push(
            div()
                .id("studioBody")
                .flex()
                .flex_col()
                .min_h_0()
                .pt(px(16.))
                .px(px(20.))
                .pb(px(20.))
                .when(fixed_h, |d| d.flex_1())
                .when(!fixed_h, |d| d.overflow_y_scroll())
                .child(body)
                .into_any_element(),
        );
        let box_el = framed("studioBox", modal_w, parts).max_h(px(max_h)).when(fixed_h, |d| d.h(px(max_h)));
        Some(
            crate::toast_tray::covering()
                .id("studioOverlay")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306b3))
                .on_click(cx.listener(|this, _, _, cx| this.studio_close(cx)))
                .child(box_el)
                .into_any_element(),
        )
    }

    /// Every window's title, its line under it (empty when the web has none), optional full-bleed
    /// top media, and its body: the one match a new tool joins.
    fn studio_body(&mut self, tool: StudioTool, modal_w: f32, max_h: f32, window: &mut Window, cx: &mut Context<Self>) -> (String, String, Option<AnyElement>, AnyElement) {
        let inner_w = (modal_w - 44.).max(260.);
        if let Some(note) = self.off("workshop") {
            return (L!("Мастерская"), String::new(), None, crate::switches::off_inline(note));
        }
        match tool {
            StudioTool::Match => (L!("Что видно в матче"), L!("Меняется только на твоём экране"), None, self.studio_match_body(cx)),
            StudioTool::Grids => (L!("Сетки героев"), L!("Герои по проценту побед, по атрибутам и по частоте пиков этого патча, прямо в выборе героя."), None, self.studio_grids_body(cx)),
            StudioTool::Rank => (L!("Свой ранг и уровни героев"), L!("Медаль и уровни Dota Plus, которые видишь только ты"), None, self.studio_rank_body(inner_w, cx)),
            StudioTool::Background => (L!("Свой фон меню"), L!("Твоя картинка или ролик за главным меню Доты"), None, self.studio_bg_body(cx)),
            StudioTool::Music => (L!("Своя музыка"), L!("Твои песни вместо фоновой музыки Доты: в меню и в матче"), None, self.studio_music_body(cx)),
            StudioTool::Effects => {
                let (title, body) = self.studio_fx_body(inner_w, window, cx);
                (title, String::new(), None, body)
            }
            StudioTool::Hud => (L!("Редактор интерфейса"), String::new(), None, self.studio_hud_body(inner_w, cx)),
            StudioTool::Icons => (
                L!("Иконки способностей"),
                L!("Любая иконка способности из предметов этого героя"),
                None,
                self.studio_icons_body(inner_w, cx),
            ),
            StudioTool::AbilityTexts => (
                L!("Тексты способностей"),
                L!("Свои названия и описания"),
                None,
                self.studio_ability_texts_body(inner_w, cx),
            ),
            StudioTool::Cursor => (
                L!("Свой курсор"),
                L!("Каждый курсор Доты — как в игре, из любого набора курсоров игры или своей картинкой."),
                None,
                self.studio_cursor_body(inner_w, cx),
            ),
            StudioTool::Portraits => match self.off("movies") {
                Some(note) => (L!("Портреты героев"), String::new(), None, crate::switches::off_inline(note)),
                None => (L!("Портреты героев"), L!("Своя картинка и свой ролик героя в выборе героя. Наведи на героя, чтобы увидеть ролик из игры."), None, self.studio_portraits_body(inner_w, window, cx)),
            },
            StudioTool::Sounds => match self.off("voice") {
                Some(note) => (L!("Свои звуки"), String::new(), None, crate::switches::off_inline(note)),
                None => (L!("Свои звуки"), L!("Способности героев, найденный матч, пинги, руны: твой файл вместо звука игры или поверх него."), None, self.studio_sounds_body(inner_w, cx)),
            },
            StudioTool::Map | StudioTool::Optimize => {
                if tool == StudioTool::Map
                    && let Some(note) = self.off("map")
                {
                    return (L!("Своя карта"), String::new(), None, crate::switches::off_inline(note));
                }
                let (title, body) = self.studio_map_body(inner_w, (max_h - HEAD_H - 40.).max(220.), window, cx);
                (title, L!("Видно это только тебе"), None, body)
            }
            StudioTool::Arcana(set) => self.studio_arcana_body(set, modal_w, cx),
        }
    }

    /// The note under a window (modal.css `.modal-note`).
    pub fn studio_note(text: String) -> Div {
        div()
            .text_size(px(12.5))
            .text_color(muted())
            .bg(surface())
            .border_1()
            .border_color(border())
            .rounded(px(RADIUS_XS))
            .py(px(9.))
            .px(px(13.))
            .line_height(gpui::relative(1.5))
            .child(text)
    }

    /// catalog.css `.map-side-label`: uppercase faint section heading with optional muted meta count.
    pub fn studio_side_label(label: String, meta: Option<String>) -> Div {
        div()
            .flex()
            .items_baseline()
            .gap(px(4.))
            .child(div().text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).text_color(faint()).child(label.to_uppercase()))
            .when_some(meta, |d, m| d.child(div().text_size(px(TEXT_XS)).text_color(muted()).child(m)))
    }

    /// modal.css `.style-btn` with its colour dot hidden (RankModal, SoundModal, PortraitStudio).
    pub fn studio_style_btn(id: SharedString, active: bool, label: String, ic: Option<&str>) -> gpui::Stateful<Div> {
        let p = primary();
        div()
            .id(id)
            .py(px(7.))
            .px(px(15.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded_full()
            .border_1()
            .border_color(if active { p } else { alpha(p, 0.55) })
            .bg(alpha(p, if active { 0.22 } else { 0.14 }))
            .text_size(px(TEXT_SM))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if active { text() } else { muted() })
            .when(active, |d| d.shadow(vec![shadow_of(alpha(p, 0.32), 0., 0., 16.)]))
            .cursor_pointer()
            .hover(|s| s.text_color(text())).lit(gpui::rgba(0), Some(if active { p } else { alpha(p, 0.80) }))
            .children(ic.map(|name| icon(name, 14.).text_color(p)))
            .child(label)
    }

    /// builder/parts.tsx `PickerSearch` (`.tb-search.item-picker-search`): search icon + text input.
    pub fn studio_search_box(input: Entity<TextInput>) -> Div {
        div()
            .h(px(34.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded_full()
            .bg(bg_elev())
            .border_1()
            .border_color(border())
            .child(icon("search", 16.).text_color(faint()))
            .child(div().flex_1().min_w_0().child(input))
    }

    /// SoundHeroes.tsx `SoundHeroHead` (workshop-windows.css `.sound-hero-head`): 96px 16:9 portrait,
    /// hero name in the display font, and "Другой герой" button on the right.
    pub(super) fn studio_hero_head(
        &self,
        portrait: Option<Arc<Image>>,
        game: bool,
        name: String,
        back_id: &'static str,
        cx: &mut Context<Self>,
        on_back: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    ) -> Div {
        let pic: AnyElement = match portrait {
            Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
            None => icon(if game { "notifications" } else { "person" }, 24.).text_color(faint()).into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .w(px(96.))
                    .h(px(54.))
                    .flex_none()
                    .rounded(px(RADIUS_SM))
                    .overflow_hidden()
                    .bg(bg_deep())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(pic),
            )
            .child(div().flex_1().min_w_0().truncate().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::SEMIBOLD).child(name))
            .child(btn(back_id, Btn::Ghost, Size::Sm, Some("swap_horiz"), L!("Другой герой")).on_click(cx.listener(move |this, _, _, cx| on_back(this, cx))))
    }

    /// SoundHeroes.tsx `SoundHeroes` (workshop-windows.css `.sound-heroes`, `.sound-hero`):
    /// searchable grid of 16:9 hero portraits with corner mark on heroes that already have edits.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn studio_hero_grid(
        &mut self,
        id_prefix: &'static str,
        inner_w: f32,
        filter: Entity<TextInput>,
        items: &[(String, String, String, bool)],
        marked: &HashSet<String>,
        mark_icon: &'static str,
        cx: &mut Context<Self>,
        on_pick: fn(&mut Shell, String, &mut Context<Shell>),
    ) -> AnyElement {
        let cols = grid_cols_fill(inner_w, 112., 8.);
        let mut grid = div().grid().grid_cols(cols).gap(px(8.)).py(px(4.)).pr(px(4.));
        for (id, portrait_hero, name, game) in items {
            let has = marked.contains(id);
            let pic: AnyElement = if *game {
                icon("notifications", 24.).text_color(faint()).into_any_element()
            } else {
                match self.portrait(portrait_hero, cx) {
                    Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                    None => icon("person", 24.).text_color(faint()).into_any_element(),
                }
            };
            let pick_id = id.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("{id_prefix}-{id}")))
                    .relative()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pb(px(4.))
                    .rounded(px(RADIUS_SM))
                    .border_1()
                    .border_color(if has { mix(primary(), 0.55, border()) } else { border() })
                    .bg(surface())
                    .text_color(if has { text() } else { muted() })
                    .overflow_hidden()
                    .cursor_pointer()
                    .hover(|s| s.text_color(text())).lit(gpui::rgba(0), Some(border_strong()))
                    .child(div().w_full().h(px(64.)).bg(bg_deep()).flex().items_center().justify_center().overflow_hidden().child(pic))
                    .child(div().w_full().px(px(4.)).text_center().truncate().text_size(px(TEXT_XS)).child(name.clone()))
                    .when(has, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(4.))
                                .right(px(4.))
                                .p(px(2.))
                                .rounded_full()
                                .bg(bg_deep())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(mark_icon, 13.).text_color(primary())),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| on_pick(this, pick_id.clone(), cx))),
            );
        }
        let body: AnyElement = if items.is_empty() {
            div().w_full().py(px(28.)).flex().justify_center().text_color(muted()).child(L!("Ничего не нашлось")).into_any_element()
        } else {
            grid.into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(Shell::studio_search_box(filter))
            .child(div().id(SharedString::from(format!("{id_prefix}Scroll"))).max_h(px(360.)).overflow_y_scroll().child(body))
            .into_any_element()
    }

    /// `.modal-actions`: the buttons at the foot of a window.
    pub fn studio_actions() -> Div {
        div().w_full().flex().flex_wrap().items_center().gap(px(10.))
    }

    /// A busy primary button: the spinner and the word, not pressable.
    pub fn studio_busy_btn(id: impl Into<gpui::ElementId>, label: String) -> gpui::Stateful<Div> {
        btn(id, Btn::Primary, Size::Md, Some("progress_activity"), label).opacity(0.6)
    }
}

/// song.ts clock: "3:07", empty for nothing read yet.
pub fn clock(s: f64) -> String {
    if s > 0. {
        format!("{}:{:02}", (s / 60.).floor() as i64, (s % 60.).floor() as i64)
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_reads_as_song_ts() {
        assert_eq!(clock(0.), "");
        assert_eq!(clock(67.), "1:07");
        assert_eq!(clock(600.), "10:00");
    }

    #[test]
    fn match_statuses_read_the_settings() {
        let s = serde_json::json!({ "stockWards": true });
        assert!(wards_on(&s));
        assert!(!looks_on(&s));
        assert!(!plus_on(&s));
    }
}
