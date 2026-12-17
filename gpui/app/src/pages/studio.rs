//! The Workshop (renderer/studio/StudioScreen.tsx, views/studio.ts, styles/studio.css): the tools
//! the app builds out of the user's own game, grouped by what in the game they change. A tile is
//! the glyph, the name, one line on what it does and the green status of what is on now. The "New"
//! mark is not ported. A tile whose window is not ported yet stands dimmed and does not press.
//! The windows open through one enum (StudioTool) and one match (`studio_body`): a new window is
//! one variant and one line there.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString, Window};
use serde_json::Value;

use super::ed_effects::EffectsUi;
use super::lib_data::BuiltBy;
use super::ed_cursor::CursorUi;
use super::ed_portraits::PortraitsUi;
use super::ed_sounds::SoundsUi;
use super::ed_hud::HudUi;
use super::ed_icons::IconsUi;
use super::studio_arcana::{set_static, ArcanaUi};
use super::studio_background::BackgroundUi;
use super::studio_grids::GridUi;
use super::studio_match::{looks_on, plus_on, wards_on, MatchUi};
use super::studio_music::MusicUi;
use super::studio_rank::RankUi;
use super::widgets::{btn, view_title, Btn, Size};
use crate::chrome::ToastKind;
use crate::i18n::{self, plural};
use crate::icons::icon;
use crate::motion::{CardIn, Enters};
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
    /// an item colour window, by the set it builds (studio_arcana.rs)
    Arcana(&'static str),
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
    /// what the tiles say is on now
    pub grid_state: Option<Value>,
    pub bg_state: Option<Value>,
    pub music_state: Option<Value>,
    pub rank_state: Option<Value>,
    /// arcana:state's available sets, one dimmed tile each (views/catalog/arcana.ts arcanaLeads)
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
    /// the window is not ported yet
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
        vec![
            (L!("Герой"), vec![
                tile("builder", "checkroom", L!("Конструктор героев"), L!("Любой предмет из игры на любого героя: наборы, арканы, персоны, стили и эффекты."), None, Open::Items),
                tile("paint", "format_paint", L!("Перекраска героя"), L!("Тело, оружие и эффекты в свои цвета, по частям. Открой героя в «Предметах» и нажми «Перекрасить»."), None, Open::Paint),
                tile("sounds", "graphic_eq", L!("Свои звуки"), L!("Способности героев, найденный матч, пинги, руны: твой файл вместо звука игры или поверх него"), None, Open::Tool(StudioTool::Sounds)),
                tile("ability-icons", "imagesmode", L!("Иконки способностей"), L!("Любая иконка способности из предметов героя: аркана, стили, наборы."), None, Open::Tool(StudioTool::Icons)),
                tile("portraits", "portrait", L!("Портреты героев"), L!("Своя картинка и свой ролик героя в выборе героя: было и стало рядом, ролик играет при наведении."), None, Open::Tool(StudioTool::Portraits)),
            ]),
            (L!("Матч"), vec![
                tile("match-looks", "groups", L!("Вид героев у всех"), L!("Твой вид на всех, кто играет твоим героем, стандартная косметика у всех и обычные портреты."), looks_on(s).then(|| L!("Включено")), Open::Tool(StudioTool::MatchLooks)),
                tile("match-wards", "visibility", L!("Варды и курьеры"), L!("Обычные варды и курьер у всех, кольца обзора вардов."), wards_on(s).then(|| L!("Включено")), Open::Tool(StudioTool::MatchWards)),
                tile("match-plus", "workspace_premium", L!("Dota Plus и чат"), L!("Всё из Dota Plus без подписки и любые смайлики в чате."), plus_on(s).then(|| L!("Включено")), Open::Tool(StudioTool::MatchPlus)),
            ]),
            (L!("Свой цвет предмета"), colors),
            (L!("Эффекты"), vec![
                tile("effects", "auto_awesome", L!("Редактор эффектов"), L!("Размер, количество, скорость и цвет любого эффекта игры."), None, Open::Tool(StudioTool::Effects)),
            ]),
            (L!("Карта"), vec![
                tile("map-make", "landscape", L!("Своя карта"), L!("Ландшафт, погода, тёмная карта, лоу-поли земля, деревья и башни для каждой стороны, в 3D до установки."), None, Open::None),
                tile("decor", "speed", L!("Оптимизация"), L!("Декор, вода, эффекты и свет: убери лишнее с карты, которая стоит, и посмотри в 3D, что пропадёт."), None, Open::None),
            ]),
            (L!("Интерфейс"), vec![
                tile("background", "wallpaper", L!("Свой фон главного меню"), L!("Картинка, GIF или видео вместо фона меню."), installed(&self.studio.bg_state).then(|| L!("Стоит")), Open::Tool(StudioTool::Background)),
                tile("music", "library_music", L!("Своя музыка"), L!("Твои песни вместо музыки игры: в меню, в матче и отдельные для драк."), (songs > 0).then(|| L!("Песен: {0}", songs)), Open::Tool(StudioTool::Music)),
                tile("hud", "dashboard_customize", L!("Редактор интерфейса"), L!("Двигай панели HUD, меняй их размер и оттенок, убирай лишнее."), None, Open::Tool(StudioTool::Hud)),
                tile("rank", "military_tech", L!("Ранг и уровни героев"), L!("Своя медаль и уровни героев на твоём экране. Видишь только ты."), installed(&self.studio.rank_state).then(|| L!("Стоит")), Open::Tool(StudioTool::Rank)),
                tile("cursor", "arrow_selector_tool", L!("Свой курсор"), L!("Одна картинка — и все курсоры игры дорисуются сами: на враге, атака, прицел, магазин. Любой можно заменить."), None, Open::Tool(StudioTool::Cursor)),
                tile("grids", "grid_view", L!("Сетки героев"), L!("Герои по проценту побед, по атрибутам и по частоте пиков этого патча, прямо в выборе героя."), self.studio.grid_state.as_ref().is_some_and(|v| v["kinds"].as_array().is_some_and(|k| !k.is_empty())).then(|| L!("Включено")), Open::Tool(StudioTool::Grids)),
            ]),
            (L!("Своё"), vec![
                tile("creator", "edit_note", L!("Кабинет автора"), L!("Собери свой мод в архив по правилам каталога: стили, обложка, описание."), None, Open::Creator),
                tile("import", "upload_file", L!("Поставить свой VPK"), L!("Мод из файла, архива или папки: приложение само узнает героя и предметы."), None, Open::Import),
                tile("ai", "auto_awesome", L!("Мод с помощью ИИ"), L!("Опиши мод словами, ИИ-ассистент соберёт его из файлов игры. Пошаговый гайд на сайте."), None, Open::Ai),
            ]),
        ]
    }

    pub fn studio_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.studio.loaded {
            self.studio_load(cx);
        }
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
                    .child(div().flex().flex_wrap().gap(px(12.)).children(cards))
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
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(view_title(L!("Мастерская")))
                    .child(
                        div()
                            .max_w(px(760.))
                            .text_size(px(TEXT_SM))
                            .text_color(muted())
                            .child(L!("Всё, что приложение собирает из файлов твоей игры: никаких скачиваний, только твоя Dota в другом виде.")),
                    )
                    .children(sections),
            )
    }

    /// `.studio-tile`: the glyph, the name, one line, the green status. Dimmed when not ported.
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
        div()
            .id(SharedString::from(format!("studio-{}-{i}", t.id)))
            .enters(CardIn { dur_ms: 350., most: 12, ..self.cards_in() }, i)
            .w(px(320.))
            .flex_1()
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
                    .hover(|s| s.bg(surface_hover()).border_color(border_strong()))
                    .on_click(cx.listener(move |this, _, _, cx| match open {
                        Open::Tool(tool) => this.studio_open(tool, cx),
                        Open::Items => this.go(Page::Items, cx),
                        Open::Paint => this.studio_paint(cx),
                        Open::Import => {
                            // views/studio.ts importVpk: the library, its import button pressed
                            this.go(Page::MyMods, cx);
                            this.call("mods:importDialog", vec![], cx, |this, r, cx| this.import_result(r, cx));
                        }
                        Open::Ai => this.open_external(ai_guide(), cx),
                        Open::Creator => this.open_creator(None, cx),
                        Open::None => {}
                    }))
            })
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
                            .gap(px(8.))
                            .text_size(px(TEXT_BASE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(div().flex_1().min_w_0().child(t.title))
                            .when(external, |d| d.child(icon("open_in_new", 14.).text_color(faint()))),
                    )
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.45)).child(t.text))
                    .when(dim, |d| d.child(div().mt(px(2.)).text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).child(L!("Пока только в обычном менеджере"))))
                    .when_some(t.status, |d, s| d.child(div().mt(px(2.)).text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).text_color(installed()).child(s))),
            )
            .into_any_element()
    }

    /// A tile pressed: the window over the page. The match windows read the settings again first
    /// (studio-options.ts openMatchOptions).
    pub fn studio_open(&mut self, tool: StudioTool, cx: &mut Context<Self>) {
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
            StudioTool::Arcana(set) => return self.studio_arcana_open(set, None, cx),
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
                self.studio.tool = Some(StudioTool::Arcana(set));
                self.studio_arcana_open(set, colour, cx);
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

    /// views/studio.ts goPaint: the first hero's window in Items, where the recolour starts.
    fn studio_paint(&mut self, cx: &mut Context<Self>) {
        self.go(Page::Items, cx);
        let first = self.items.as_ref().and_then(|d| d.heroes.iter().min_by_key(|h| h.label.to_lowercase())).map(|h| h.id.to_string());
        if let Some(hero) = first {
            self.open_hero(hero, cx);
        }
    }

    pub fn studio_close(&mut self, cx: &mut Context<Self>) {
        self.studio.tool = None;
        self.items_ui.held = None;
        cx.notify();
    }

    /// The window over the page, or nothing. One match dispatches every window: a new tool is one
    /// line here and one in `studio_body`.
    pub fn studio_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tool = self.studio.tool?;
        let (title, sub, body) = self.studio_body(tool, window, cx);
        let wide = matches!(tool, StudioTool::Rank | StudioTool::Music | StudioTool::Hud | StudioTool::Icons);
        Some(
            div()
                .id("studioOverlay")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                .on_click(cx.listener(|this, _, _, cx| this.studio_close(cx)))
                .child(
                    div()
                        .id("studioBox")
                        .relative()
                        .w(px(if matches!(tool, StudioTool::Cursor | StudioTool::Portraits | StudioTool::Sounds | StudioTool::Effects) { 900. } else if wide { 680. } else { 560. }))
                        .max_h(px(780.))
                        .overflow_y_scroll()
                        .pt(px(16.))
                        .px(px(22.))
                        .pb(px(22.))
                        .flex()
                        .flex_col()
                        .gap(px(13.))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(border_strong())
                        .rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.), shadow_of(alpha(primary(), 0.10), 0., 0., 50.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(12.))
                                .child(div().flex_1().font_family(HEAD).text_size(px(20.)).font_weight(FontWeight::EXTRA_BOLD).child(title))
                                .child(
                                    div()
                                        .id("studioClose")
                                        .size(px(30.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(border())
                                        .text_color(muted())
                                        .cursor_pointer()
                                        .hover(|s| s.bg(alpha(danger(), 0.85)).text_color(white()))
                                        .child(icon("close", 18.))
                                        .on_click(cx.listener(|this, _, _, cx| this.studio_close(cx))),
                                ),
                        )
                        .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.45)).child(sub))
                        .child(body),
                )
                .into_any_element(),
        )
    }

    /// Every window's title, its line under it and its body: the one match a new tool joins.
    fn studio_body(&mut self, tool: StudioTool, window: &mut Window, cx: &mut Context<Self>) -> (String, String, AnyElement) {
        match tool {
            StudioTool::MatchLooks => (L!("Вид героев у всех"), L!("Твой вид на всех, кто играет твоим героем, стандартная косметика у всех и обычные портреты."), self.studio_match_body(StudioTool::MatchLooks, cx)),
            StudioTool::MatchWards => (L!("Варды и курьеры"), L!("Обычные варды и курьер у всех, кольца обзора вардов."), self.studio_match_body(StudioTool::MatchWards, cx)),
            StudioTool::MatchPlus => (L!("Dota Plus и чат"), L!("Всё из Dota Plus без подписки и любые смайлики в чате."), self.studio_match_body(StudioTool::MatchPlus, cx)),
            StudioTool::Grids => (L!("Сетки героев"), L!("Герои по проценту побед, по атрибутам и по частоте пиков этого патча, прямо в выборе героя."), self.studio_grids_body(cx)),
            StudioTool::Rank => (L!("Свой ранг и уровни героев"), L!("Медаль и уровни Dota Plus, которые видишь только ты"), self.studio_rank_body(cx)),
            StudioTool::Background => (L!("Свой фон меню"), L!("Твоя картинка или ролик за главным меню Доты"), self.studio_bg_body(cx)),
            StudioTool::Music => (L!("Своя музыка"), L!("Твои песни вместо фоновой музыки Доты: в меню и в матче"), self.studio_music_body(cx)),
            StudioTool::Effects => {
                let (title, body) = self.studio_fx_body(window, cx);
                (title, L!("Размер, количество, скорость и цвет любого эффекта игры."), body)
            }
            StudioTool::Hud => (L!("Редактор интерфейса"), L!("Двигай панели HUD, меняй их размер и оттенок, убирай лишнее."), self.studio_hud_body(cx)),
            StudioTool::Icons => (L!("Иконки способностей"), L!("Любая иконка способности из предметов этого героя"), self.studio_icons_body(cx)),
            StudioTool::Cursor => (L!("Свой курсор"), L!("Каждый курсор Доты — как в игре, из любого набора курсоров игры или своей картинкой."), self.studio_cursor_body(cx)),
            StudioTool::Portraits => (L!("Портреты героев"), L!("Своя картинка и свой ролик героя в выборе героя: было и стало рядом, ролик играет при наведении."), self.studio_portraits_body(cx)),
            StudioTool::Sounds => (L!("Свои звуки"), L!("Способности героев, найденный матч, пинги, руны: твой файл вместо звука игры или поверх него"), self.studio_sounds_body(cx)),
            StudioTool::Arcana(set) => self.studio_arcana_body(set, cx),
        }
    }

    /// The note under a window (`.modal-note`).
    pub fn studio_note(text: String) -> Div {
        div().text_size(px(TEXT_XS)).text_color(faint()).line_height(gpui::relative(1.5)).child(text)
    }

    /// `.modal-actions`: the buttons at the foot of a window.
    pub fn studio_actions() -> Div {
        div().flex().flex_wrap().gap(px(10.))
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

/// The count of songs as the window's own plural (views/studio.ts).
pub fn songs_words(n: usize) -> String {
    format!("{n} {}", plural(n as i64, "песня", "песни", "песен"))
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
