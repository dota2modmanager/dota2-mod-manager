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
use super::ed_cursor::CursorUi;
use super::ed_effects::EffectsUi;
use super::ed_hud::HudUi;
use super::ed_icons::IconsUi;
use super::ed_portraits::PortraitsUi;
use super::ed_sounds::SoundsUi;
use super::lib_data::BuiltBy;
use super::map_window::{MapKind, MapUi};
use super::profile::grid_cols_fill;
use super::studio_arcana::{set_static, ArcanaUi};
use super::studio_background::BackgroundUi;
use super::studio_grids::GridUi;
use super::studio_match::{looks_on, plus_on, wards_on, MatchUi};
use super::studio_music::MusicUi;
use super::studio_rank::RankUi;
use super::widgets::{btn, framed, view_title, Btn, Size};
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
    MatchLooks,
    MatchWards,
    MatchPlus,
    Grids,
    Rank,
    Background,
    Music,
    Effects,
    Hud,
    Icons,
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
    fn icon(self) -> &'static str {
        match self {
            StudioTool::MatchLooks => "groups",
            StudioTool::MatchWards => "visibility",
            StudioTool::MatchPlus => "workspace_premium",
            StudioTool::Grids => "grid_view",
            StudioTool::Rank => "military_tech",
            StudioTool::Background => "wallpaper",
            StudioTool::Music => "library_music",
            StudioTool::Effects => "auto_awesome",
            StudioTool::Hud => "dashboard_customize",
            StudioTool::Icons => "imagesmode",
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
    /// no window: an item colour the app does not know
    None,
}

struct Tile {
    id: &'static str,
    ic: &'static str,
    title: String,
    text: String,
    status: Option<String>,
    open: Open,
    picture: Option<String>,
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

    /// The groups and their tiles, as views/studio.ts groups() lists them.
    fn studio_groups(&self) -> Vec<(String, Vec<Tile>)> {
        let s = &self.studio.settings;
        let installed = |v: &Option<Value>| v.as_ref().is_some_and(|v| !v["installed"].is_null());
        let tile = |id: &'static str, ic: &'static str, title: String, text: String, status: Option<String>, open: Open| Tile {
            id,
            ic,
            title,
            text,
            status,
            open,
            picture: None,
        };
        let mut colors: Vec<Tile> = vec![];
        for a in &self.studio.arcanas {
            colors.push(Tile {
                id: "arcana",
                ic: "palette",
                title: a["name"].as_str().unwrap_or("").to_string(),
                text: L!("Любой из призматических гемов игры или свой цвет, на модели и на эффектах."),
                status: (!a["installed"]["color"].is_null()).then(|| L!("Свой цвет стоит")),
                open: a["set"].as_str().and_then(set_static).map_or(Open::None, |s| Open::Tool(StudioTool::Arcana(s))),
                picture: a["picture"].as_str().map(str::to_string),
            });
        }
        let songs = self.studio.music_state.as_ref().filter(|v| v["installed"] == true).map(|v| v["songs"].as_array().map_or(0, Vec::len)).unwrap_or(0);
        let sounds_on = self.lib.extras.values().filter(|e| matches!(e.built_by, Some(BuiltBy::Sounds(_)))).count();
        let icons_on = self.lib.extras.values().filter(|e| matches!(e.built_by, Some(BuiltBy::Icons(_)))).count();
        let portraits_on = self.studio.portraits_state.as_ref().and_then(|v| v["own"].as_object()).map_or(0, |o| o.len());
        let hud_changed = self.studio.hud_state.as_ref().filter(|v| v["installed"].is_object()).map(|v| v["installed"]["parts"].as_array().map_or(2, Vec::len));
        let cursor_on = self.lib.extras.values().any(|e| matches!(e.built_by, Some(BuiltBy::Tool(StudioTool::Cursor))));
        let map_on = self.lib.extras.values().any(|e| e.on && e.of_map);
        let lighter = self.lib.extras.values().any(|e| e.on && e.built_by == Some(BuiltBy::Tool(StudioTool::Optimize)));
        let painted = self.lib.extras.values().filter(|e| e.on && matches!(e.built_by, Some(BuiltBy::Paint(_)))).count();
        let effects_on = self.lib.extras.values().filter(|e| e.on && e.of_effect).count();
        vec![
            (L!("Герой"), vec![
                tile("builder", "checkroom", L!("Конструктор героев"), L!("Любой предмет из игры на любого героя: наборы, арканы, персоны, стили и эффекты."), None, Open::Items),
                tile("paint", "format_paint", L!("Перекраска героя"), L!("Тело, оружие и эффекты в свои цвета, по частям. Открой героя в «Предметах» и нажми «Перекрасить»."), (painted > 0).then(|| L!("Героев перекрашено: {0}", painted)), Open::Paint),
                tile("sounds", "graphic_eq", L!("Свои звуки"), L!("Способности героев, найденный матч, пинги, руны: твой файл вместо звука игры или поверх него."), (sounds_on > 0).then(|| L!("Героев со своими звуками: {0}", sounds_on)), Open::Tool(StudioTool::Sounds)),
                tile("ability-icons", "imagesmode", L!("Иконки способностей"), L!("Любая иконка способности из предметов героя: аркана, стили, наборы."), (icons_on > 0).then(|| L!("Героев со своими иконками: {0}", icons_on)), Open::Tool(StudioTool::Icons)),
                tile("portraits", "portrait", L!("Портреты героев"), L!("Своя картинка и свой ролик героя в выборе героя: было и стало рядом, ролик играет при наведении."), (portraits_on > 0).then(|| L!("Героев со своими портретами: {0}", portraits_on)), Open::Tool(StudioTool::Portraits)),
            ]),
            (L!("Матч"), vec![
                tile("match-looks", "groups", L!("Вид героев у всех"), L!("Твой вид на всех, кто играет твоим героем, стандартная косметика у всех и обычные портреты."), looks_on(s).then(|| L!("Включено")), Open::Tool(StudioTool::MatchLooks)),
                tile("match-wards", "visibility", L!("Варды и курьеры"), L!("Обычные варды и курьер у всех, кольца обзора вардов."), wards_on(s).then(|| L!("Включено")), Open::Tool(StudioTool::MatchWards)),
                tile("match-plus", "workspace_premium", L!("Dota Plus и чат"), L!("Всё из Dota Plus без подписки и любые смайлики в чате."), plus_on(s).then(|| L!("Включено")), Open::Tool(StudioTool::MatchPlus)),
            ]),
            (L!("Свой цвет предмета"), colors),
            (L!("Эффекты"), vec![
                tile("effects", "auto_awesome", L!("Редактор эффектов"), L!("Размер, количество, скорость и цвет любого эффекта игры."), (effects_on > 0).then(|| L!("Эффектов изменено: {0}", effects_on)), Open::Tool(StudioTool::Effects)),
            ]),
            (L!("Карта"), vec![
                tile("map-make", "landscape", L!("Своя карта"), L!("Ландшафт, погода, тёмная карта, лоу-поли земля, деревья и башни для каждой стороны, в 3D до установки."), map_on.then(|| L!("Стоит")), Open::Tool(StudioTool::Map)),
                tile("decor", "speed", L!("Оптимизация"), L!("Декор, вода, эффекты и свет: убери лишнее с карты, которая стоит, и посмотри в 3D, что пропадёт."), lighter.then(|| L!("Стоит")), Open::Tool(StudioTool::Optimize)),
            ]),
            (L!("Интерфейс"), vec![
                tile("background", "wallpaper", L!("Свой фон главного меню"), L!("Картинка, GIF или видео вместо фона меню."), installed(&self.studio.bg_state).then(|| L!("Стоит")), Open::Tool(StudioTool::Background)),
                tile("music", "library_music", L!("Своя музыка"), L!("Твои песни вместо музыки игры: в меню, в матче и отдельные для драк."), (songs > 0).then(|| L!("Песен: {0}", songs)), Open::Tool(StudioTool::Music)),
                tile("hud", "dashboard_customize", L!("Редактор интерфейса"), L!("Двигай панели HUD, меняй их размер и оттенок, убирай лишнее."), hud_changed.map(|n| L!("Панелей изменено: {0}", n)), Open::Tool(StudioTool::Hud)),
                tile("rank", "military_tech", L!("Ранг и уровни героев"), L!("Своя медаль и уровни героев на твоём экране. Видишь только ты."), installed(&self.studio.rank_state).then(|| L!("Стоит")), Open::Tool(StudioTool::Rank)),
                tile("cursor", "arrow_selector_tool", L!("Свой курсор"), L!("Одна картинка — и все курсоры игры дорисуются сами: на враге, атака, прицел, магазин. Любой можно заменить."), cursor_on.then(|| L!("Стоит")), Open::Tool(StudioTool::Cursor)),
                tile("grids", "grid_view", L!("Сетки героев"), L!("Герои по проценту побед, по атрибутам и по частоте пиков этого патча, прямо в выборе героя."), self.studio.grid_state.as_ref().is_some_and(|v| v["kinds"].as_array().is_some_and(|k| !k.is_empty())).then(|| L!("Включено")), Open::Tool(StudioTool::Grids)),
            ]),
            (L!("Своё"), vec![
                tile("creator", "edit_note", L!("Кабинет автора"), L!("Собери свой мод в архив по правилам каталога: стили, обложка, описание."), None, Open::Creator),
                tile("import", "upload_file", L!("Поставить свой VPK"), L!("Мод из файла, архива или папки: приложение само узнает героя и предметы."), None, Open::Import),
                tile("ai", "auto_awesome", L!("Мод с помощью ИИ"), L!("Опиши мод словами, ИИ-ассистент соберёт его из файлов игры. Пошаговый гайд на сайте."), None, Open::Ai),
            ]),
        ]
    }

    pub fn studio_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.studio.loaded {
            self.studio_load(cx);
        }
        // base.css #view-root padding (26px left/right) and studio.css .studio-grid minmax(300px, 1fr)
        let content_w = (f32::from(window.viewport_size().width) - 52.).max(300.);
        let cols = grid_cols_fill(content_w, 300., 12.);
        let groups = self.studio_groups();
        let mut i = 0usize;
        let mut sections: Vec<AnyElement> = vec![];
        for (title, tiles) in groups.into_iter().filter(|(_, t)| !t.is_empty()) {
            let cards: Vec<AnyElement> = tiles
                .into_iter()
                .map(|t| {
                    let e = self.studio_tile(t, i, cx);
                    i += 1;
                    e
                })
                .collect();
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title))
                    .child(div().grid().grid_cols(cols).gap(px(12.)).children(cards))
                    .into_any_element(),
            );
        }
        div()
            .id("studio")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .pt(px(22.))
                    .pb(px(90.))
                    .px(px(26.))
                    .flex()
                    .flex_col()
                    .gap(px(32.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(4.))
                            .child(view_title(L!("Мастерская")))
                            .child(
                                div()
                                    .max_w(px(900.))
                                    .text_size(px(TEXT_SM))
                                    .text_color(muted())
                                    .child(L!("Всё, что приложение собирает из файлов твоей игры: никаких скачиваний, только твоя Dota в другом виде.")),
                            ),
                    )
                    .children(sections),
            )
    }

    /// `.studio-tile`: the glyph, the name, one line, the green status. Dimmed when it opens nothing.
    fn studio_tile(&mut self, t: Tile, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let dim = t.open == Open::None;
        let is_on = t.status.is_some();
        let glyph: AnyElement = match &t.picture {
            Some(pic) if pic.starts_with("data:") => match crate::previews::from_data_uri(pic) {
                Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(RADIUS_SM))),
                None => icon(t.ic, 24.).text_color(primary()).into_any_element(),
            },
            Some(pic) => self.cover_in(Some(pic), RADIUS_SM, cx),
            None => icon(t.ic, 24.).text_color(primary()).into_any_element(),
        };
        let external = t.open == Open::Ai;
        let open = t.open;
        let tile = t.id;
        let fresh = self.kept.studio_is_new(tile);
        div()
            .id(SharedString::from(format!("studio-{}-{i}", t.id)))
            .enters(CardIn { dur_ms: 350., most: 12, ..self.cards_in() }, i)
            .min_w_0()
            .flex()
            .items_start()
            .gap(px(12.))
            .p(px(16.))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(if is_on { alpha(installed(), 0.30) } else { border() })
            .bg(surface())
            .when(dim, |d| d.opacity(0.45))
            .when(!dim, |d| {
                d.cursor_pointer()
                    .lit(surface_hover(), Some(border_strong()))
                    .active(|s| s.bg(state_active()))
                    .on_click(cx.listener(move |this, _, _, cx| this.studio_press(tile, open, cx)))
            })
            .relative()
            .when(fresh, |d| d.child(super::widgets::new_tag().absolute().top(px(12.)).right(px(12.))))
            .child(div().size(px(44.)).flex_none().rounded(px(RADIUS_SM)).bg(primary_dim()).flex().items_center().justify_center().overflow_hidden().child(glyph))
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
                            .items_center()
                            .flex_wrap()
                            .gap(px(8.))
                            .text_size(px(TEXT_BASE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(gpui::relative(1.25))
                            .child(t.title)
                            .when(external, |d| d.child(icon("open_in_new", 16.).text_color(faint()))),
                    )
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.5)).child(t.text))
                    .when(dim, |d| d.child(div().mt(px(4.)).text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).child(L!("Пока только в обычном менеджере"))))
                    .when_some(t.status, |d, s| d.child(div().mt(px(4.)).text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).text_color(installed()).child(s))),
            )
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
            Open::None => {}
        }
    }

    /// The Workshop's tiles a catalog search names, as lead cards (search_tools.rs).
    pub(super) fn studio_leads(&self, query: &str) -> Vec<LeadCard> {
        let ids = super::search_tools::tools_for(query);
        if ids.is_empty() {
            return vec![];
        }
        let tiles = self.studio_groups().into_iter().flat_map(|(_, tiles)| tiles);
        tiles
            .filter(|t| ids.contains(&t.id))
            .map(|t| LeadCard::Studio { id: t.id, ic: t.ic, title: t.title, installed: t.status.is_some(), text: t.status.unwrap_or(t.text) })
            .collect()
    }

    /// A lead card out of [`Self::studio_leads`] pressed: what its tile does.
    pub(super) fn studio_press_lead(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let open = self.studio_groups().into_iter().flat_map(|(_, tiles)| tiles).find(|t| t.id == id).map(|t| t.open);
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
            StudioTool::Cursor => self.studio.cursor.reset(),
            StudioTool::Portraits => self.studio.portraits = Default::default(),
            StudioTool::Sounds => self.studio.sounds = Default::default(),
            StudioTool::Map => self.studio.map = MapUi::new(MapKind::Map),
            StudioTool::Optimize => self.studio.map = MapUi::new(MapKind::Optimize),
            _ => {}
        }
        if matches!(tool, StudioTool::MatchLooks | StudioTool::MatchWards | StudioTool::MatchPlus) {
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
        match tool {
            StudioTool::MatchLooks => (L!("Вид героев у всех"), L!("Твой вид на всех, кто играет твоим героем, стандартная косметика у всех и обычные портреты."), None, self.studio_match_body(StudioTool::MatchLooks, cx)),
            StudioTool::MatchWards => (L!("Варды и курьеры"), L!("Обычные варды и курьер у всех, кольца обзора вардов."), None, self.studio_match_body(StudioTool::MatchWards, cx)),
            StudioTool::MatchPlus => (L!("Dota Plus и чат"), L!("Всё из Dota Plus без подписки и любые смайлики в чате."), None, self.studio_match_body(StudioTool::MatchPlus, cx)),
            StudioTool::Grids => (L!("Сетки героев"), L!("Герои по проценту побед, по атрибутам и по частоте пиков этого патча, прямо в выборе героя."), None, self.studio_grids_body(cx)),
            StudioTool::Rank => (L!("Свой ранг и уровни героев"), L!("Медаль и уровни Dota Plus, которые видишь только ты"), None, self.studio_rank_body(inner_w, cx)),
            StudioTool::Background => (L!("Свой фон меню"), L!("Твоя картинка или ролик за главным меню Доты"), None, self.studio_bg_body(cx)),
            StudioTool::Music => (L!("Своя музыка"), L!("Твои песни вместо фоновой музыки Доты: в меню и в матче"), None, self.studio_music_body(cx)),
            StudioTool::Effects => {
                let (title, body) = self.studio_fx_body(inner_w, window, cx);
                (title, String::new(), None, body)
            }
            StudioTool::Hud => (L!("Редактор интерфейса"), String::new(), None, self.studio_hud_body(inner_w, cx)),
            StudioTool::Icons => (L!("Иконки способностей"), L!("Любая иконка способности из предметов этого героя"), None, self.studio_icons_body(inner_w, cx)),
            StudioTool::Cursor => (L!("Свой курсор"), L!("Каждый курсор Доты — как в игре, из любого набора курсоров игры или своей картинкой."), None, self.studio_cursor_body(inner_w, cx)),
            StudioTool::Portraits => (L!("Портреты героев"), L!("Своя картинка и свой ролик героя в выборе героя. Наведи на героя, чтобы увидеть ролик из игры."), None, self.studio_portraits_body(inner_w, window, cx)),
            StudioTool::Sounds => (L!("Свои звуки"), L!("Способности героев, найденный матч, пинги, руны: твой файл вместо звука игры или поверх него."), None, self.studio_sounds_body(inner_w, cx)),
            StudioTool::Map | StudioTool::Optimize => {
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
