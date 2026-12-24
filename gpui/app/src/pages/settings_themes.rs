//! Settings, "Themes" (renderer/settings/ThemesBlock.tsx, ui/theme-list.ts, ui/custom-theme.ts,
//! styles/settings.css `.theme-grid`): every theme drawn as a miniature window in its own palette,
//! plus loading, saving and dropping a user theme JSON file with WCAG readability checks.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, relative, Context, Div, FontWeight, Rgba, SharedString,
};
use serde_json::{json, Map, Value};

use super::settings::{row_more, row_wide_first, section};
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

/// ui/theme-list.ts: eight hero palettes, then the app's own six.
const HERO_THEMES: [&str; 8] = ["ursa", "brew", "fura", "storm", "invoker", "meepo", "bh", "axe"];
const EXTRA_THEMES: [&str; 6] = ["sunset", "abyss", "neon", "rgb", "plasma", "toxic"];

/// ui/custom-theme.ts ROLES: the fourteen Material 3 roles a custom theme file sets.
const ROLES: [&str; 14] = [
    "primary",
    "accent",
    "on-primary",
    "primary-container",
    "on-primary-container",
    "secondary",
    "surface",
    "surface-low",
    "surface-container",
    "surface-high",
    "surface-highest",
    "on-surface",
    "on-surface-variant",
    "outline",
];

/// ui/custom-theme.ts READS: foreground/background pairs that must clear WCAG contrast.
const READS: [(&str, &str, f64); 6] = [
    ("on-surface", "surface", 4.5),
    ("on-surface", "surface-container", 4.5),
    ("on-surface-variant", "surface", 3.0),
    ("on-primary", "primary", 4.5),
    ("primary", "surface", 3.0),
    ("on-primary-container", "primary-container", 4.5),
];

const MAX_THEME_BYTES: u64 = 5 * 1024 * 1024;
const MAX_PICTURE_BYTES: usize = 3 * 1024 * 1024;

/// A validated user theme from JSON (ui/custom-theme.ts CustomTheme).
#[derive(Clone)]
pub struct CustomTheme {
    pub name: String,
    pub palette: Palette,
    pub background: Option<String>,
    /// the background read once, to be drawn under the window (custom-theme.ts themeCss)
    pub picture: Option<std::sync::Arc<gpui::Image>>,
}

/// Every theme listed in Settings, in ui/theme-list.ts `themeChoices` order.
pub fn theme_choices(has_custom: bool, has_secret: bool, has_blood: bool, has_winter: bool) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = HERO_THEMES.into_iter().chain(EXTRA_THEMES).collect();
    if has_custom {
        out.push("custom");
    }
    if has_secret {
        out.push("secret");
    }
    if has_blood {
        out.push("blood");
    }
    if has_winter {
        out.push("winter");
    }
    out
}

/// ui/season.ts EVENTS: Halloween is put away (`off`), and the bloody night and the pumpkin with it.
pub const HALLOWEEN_ON: bool = false;

/// The themes the mascot goes round: the heroes, then what was earned, and the user's own last, for
/// a press on a theme with no hero goes to the first of them.
pub fn theme_round(has_custom: bool, has_secret: bool, has_blood: bool, has_winter: bool) -> Vec<&'static str> {
    let mut round = theme_choices(false, has_secret, has_blood, has_winter);
    round.retain(|id| !EXTRA_THEMES.contains(id));
    round.extend(has_custom.then_some("custom"));
    round
}

/// Full theme name as Settings shows it (ui/theme-list.ts themeName).
pub fn theme_name(id: &str, custom: Option<&CustomTheme>) -> String {
    match id {
        "ursa" => "Ursa".into(),
        "brew" => "Brewmaster".into(),
        "fura" => "Nature's Prophet".into(),
        "storm" => "Storm Spirit".into(),
        "invoker" => "Invoker".into(),
        "meepo" => "Meepo".into(),
        "bh" => "Bounty Hunter".into(),
        "axe" => "Axe".into(),
        "sunset" => L!("Закат"),
        "abyss" => L!("Бездна"),
        "neon" => L!("Неон"),
        "rgb" => "RGB".into(),
        "plasma" => L!("Плазма"),
        "toxic" => L!("Токсик"),
        "custom" => custom.map(|t| t.name.clone()).unwrap_or_else(|| L!("Моя тема")),
        "secret" => L!("Секретная"),
        "blood" => L!("Кровавая ночь"),
        "winter" => L!("Зима"),
        other => other.into(),
    }
}

/// Relative luminance as WCAG 2 counts it (custom-theme.ts luminance).
fn luminance(c: Rgba) -> f64 {
    let lin = |ch: f32| {
        let v = ch as f64;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// Contrast ratio between two colours, 1 to 21 (custom-theme.ts contrast).
pub fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn valid_picture_data_uri(s: &str) -> bool {
    let Some(rest) = s
        .strip_prefix("data:image/png;base64,")
        .or_else(|| s.strip_prefix("data:image/jpeg;base64,"))
        .or_else(|| s.strip_prefix("data:image/webp;base64,"))
    else {
        return false;
    };
    let trimmed = rest.trim_end_matches('=');
    rest.len() - trimmed.len() <= 2 && !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

/// Validates a theme JSON string as custom-theme.ts `parseTheme` does.
pub fn parse_theme(text: &str) -> Result<CustomTheme, String> {
    let raw: Value = serde_json::from_str(text).map_err(|_| L!("Это не JSON"))?;
    let obj = raw.as_object().ok_or_else(|| L!("В файле нет темы"))?;
    let extra: Vec<&str> = obj.keys().map(String::as_str).filter(|k| !matches!(*k, "name" | "colors" | "background")).collect();
    if !extra.is_empty() {
        return Err(L!("Лишние поля: {0}", extra.join(", ")));
    }
    let name: String = obj.get("name").and_then(Value::as_str).unwrap_or("").trim().chars().take(40).collect();
    if name.is_empty() {
        return Err(L!("У темы нет имени"));
    }
    let colors_obj = obj.get("colors").and_then(Value::as_object).ok_or_else(|| L!("У темы нет цветов"))?;
    let unknown: Vec<&str> = colors_obj.keys().map(String::as_str).filter(|k| !ROLES.contains(k)).collect();
    if !unknown.is_empty() {
        return Err(L!("Таких цветов тема не задаёт: {0}", unknown.join(", ")));
    }
    let missing: Vec<&str> = ROLES.iter().copied().filter(|r| !colors_obj.contains_key(*r)).collect();
    if !missing.is_empty() {
        return Err(L!("Не хватает цветов: {0}", missing.join(", ")));
    }
    let mut parsed: HashMap<&str, Rgba> = HashMap::with_capacity(ROLES.len());
    let mut bad: Vec<&str> = vec![];
    for role in ROLES {
        match colors_obj.get(role).and_then(Value::as_str).and_then(parse_hex) {
            Some(c) => {
                parsed.insert(role, c);
            }
            None => bad.push(role),
        }
    }
    if !bad.is_empty() {
        return Err(L!("Не цвет вида #a1b2c3: {0}", bad.join(", ")));
    }
    for (fg, bg, need) in READS {
        let got = contrast(parsed[fg], parsed[bg]);
        if got < need {
            return Err(L!("Текст не читается: {0} на {1}, контраст {2} из нужных {3}", fg, bg, format!("{got:.1}"), need));
        }
    }
    let background = match obj.get("background") {
        None => None,
        Some(v) => {
            let s = v.as_str().filter(|s| valid_picture_data_uri(s)).ok_or_else(|| L!("Фон должен быть картинкой PNG, JPEG или WebP внутри файла"))?;
            if (s.len() as f64) * 0.75 > MAX_PICTURE_BYTES as f64 {
                return Err(L!("Фон больше 3 МБ"));
            }
            Some(s.to_string())
        }
    };
    let palette = Palette {
        primary: parsed["primary"],
        accent: parsed["accent"],
        on_primary: parsed["on-primary"],
        primary_container: parsed["primary-container"],
        on_primary_container: parsed["on-primary-container"],
        secondary: parsed["secondary"],
        surface: parsed["surface"],
        surface_low: parsed["surface-low"],
        surface_container: parsed["surface-container"],
        surface_high: parsed["surface-high"],
        surface_highest: parsed["surface-highest"],
        on_surface: parsed["on-surface"],
        on_surface_variant: parsed["on-surface-variant"],
        outline: parsed["outline"],
        error: gpui::rgb(0xffb4ab),
        trim: None,
        trim_stops: None,
        trim_pan: 14.,
        btn: None,
        btn_stops: None,
        btn_angle: 135.,
        glow: None,
        bg_glow: None,
    };
    let picture = background.as_deref().and_then(crate::previews::from_data_uri);
    Ok(CustomTheme { name, palette, background, picture })
}

/// Serializes a palette as a shareable theme JSON (custom-theme.ts `themeFile`).
pub fn format_theme_file(name: &str, p: Palette, background: Option<&str>) -> String {
    let mut colors = Map::new();
    for (role, c) in [
        ("primary", p.primary),
        ("accent", p.accent),
        ("on-primary", p.on_primary),
        ("primary-container", p.primary_container),
        ("on-primary-container", p.on_primary_container),
        ("secondary", p.secondary),
        ("surface", p.surface),
        ("surface-low", p.surface_low),
        ("surface-container", p.surface_container),
        ("surface-high", p.surface_high),
        ("surface-highest", p.surface_highest),
        ("on-surface", p.on_surface),
        ("on-surface-variant", p.on_surface_variant),
        ("outline", p.outline),
    ] {
        colors.insert(role.into(), json!(format_hex(c)));
    }
    let mut root = Map::new();
    root.insert("name".into(), json!(name));
    root.insert("colors".into(), Value::Object(colors));
    if let Some(bg) = background {
        root.insert("background".into(), json!(bg));
    }
    let body = serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default();
    format!("{body}\n")
}

fn custom_theme_path() -> PathBuf {
    crate::data::real_user_data().join("custom-theme.json")
}

/// Loads the user's kept custom theme from userData, if present and still valid.
pub fn load_stored_theme() -> Option<CustomTheme> {
    let text = std::fs::read_to_string(custom_theme_path()).ok()?;
    parse_theme(&text).ok()
}

fn store_custom_theme(theme: Option<&CustomTheme>) {
    let path = custom_theme_path();
    match theme {
        Some(t) => {
            let _ = std::fs::write(path, format_theme_file(&t.name, t.palette, t.background.as_deref()));
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// One theme card (ThemesBlock.tsx ThemeCard, settings.css `.theme-card`): a miniature window drawn
/// in the theme's own Material 3 roles, with three palette dots, the full name and an active check.
fn theme_card(id: &str, name: String, p: Palette, on: bool, cx: &mut Context<Shell>) -> gpui::AnyElement {
    let trim = div().h(px(2.)).w_full().map(|d| match p.trim {
        Some((a, b)) => d.bg(linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.))),
        None => d.bg(p.primary),
    });
    let bar = div().h(px(11.)).flex_none().flex().flex_col().justify_end().bg(p.surface_low).child(trim);

    let side = div()
        .w(relative(0.26))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(px(4.))
        .rounded(px(4.))
        .bg(p.surface_container)
        .child(div().h(px(5.)).rounded(px(3.)).bg(p.primary))
        .child(div().h(px(5.)).rounded(px(3.)).bg(alpha(p.on_surface_variant, 0.40)))
        .child(div().h(px(5.)).rounded(px(3.)).bg(alpha(p.on_surface_variant, 0.40)));

    let tile = || {
        div()
            .flex_1()
            .h_full()
            .rounded(px(4.))
            .overflow_hidden()
            .bg(p.surface_high)
            .child(div().h(px(2.)).w_full().bg(alpha(p.secondary, 0.60)))
    };
    let btn_pill = div().w(relative(0.44)).h(px(9.)).rounded(px(5.)).map(|d| match p.btn {
        _ if p.btn_stops.is_some() => d.flex().children(p.btn_stops.into_iter().flat_map(|s| crate::theme_fx::strips(s, true))),
        Some((a, b)) => d.bg(linear_gradient(135., linear_color_stop(a, 0.), linear_color_stop(b, 1.))),
        None => d.bg(p.primary),
    });
    let main = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().flex_1().min_h_0().flex().gap(px(4.)).child(tile()).child(tile()))
        .child(div().flex().justify_end().child(btn_pill));

    let look = div()
        .h(px(78.))
        .w_full()
        .rounded(px(8.))
        .overflow_hidden()
        .flex()
        .flex_col()
        .bg(p.surface)
        .border_1()
        .border_color(alpha(p.outline, 0.35))
        .child(bar)
        .child(div().flex_1().min_h_0().flex().gap(px(5.)).p(px(5.)).child(side).child(main));

    let dot = |colour: Rgba, first: bool| {
        div()
            .size(px(10.))
            .flex_none()
            .rounded_full()
            .bg(colour)
            .border(px(1.5))
            .border_color(surface_solid())
            .when(!first, |d| d.ml(px(-4.)))
    };
    let dots = div().flex().flex_none().items_center().child(dot(p.primary, true)).child(dot(p.secondary, false)).child(dot(p.surface_highest, false));

    let id_owned = id.to_string();
    div()
        .id(SharedString::from(format!("theme-{id_owned}")))
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(px(12.))
        // the active ring is a 2px border, not a shadow: GPUI paints a shadow under the whole
        // card, and it shows through the see-through card face
        .map(|d| if on { d.border_2().p(px(7.)) } else { d.border_1().p(px(8.)) })
        .cursor_pointer()
        .bg(surface_hover())
        .border_color(if on { primary() } else { border() })
        .hover(move |st| st.border_color(alpha(p.primary, 0.55)).shadow(vec![shadow_of(gpui::rgba(0x00000047), 0., 6., 18.)]))
        .relative()
        .child(look)
        // over the picture: beside the name it cut the longest one
        .when(on, |d| d.child(div().absolute().top(px(14.)).right(px(14.)).rounded_full().bg(p.surface).child(icon("check_circle", 18.).text_color(p.primary))))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .child(dots)
                .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(name)),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.wear_theme(id_owned.clone(), cx)))
        .into_any_element()
}

impl Shell {
    /// Settings, "Темы" (ThemesBlock.tsx): the theme card grid and the custom-theme-from-file row.
    pub fn settings_themes(&mut self, body_w: f32, cx: &mut Context<Self>) -> Div {
        let mut s = section("palette", L!("Темы"));

        let current = self.settings.theme.clone();
        let custom = self.set_ui.custom_theme.clone();
        let choices = theme_choices(custom.is_some(), self.set_ui.secret_on, self.set_ui.blood_on && HALLOWEEN_ON, self.event_on);
        // settings.css: `grid-template-columns: repeat(auto-fill, minmax(138px, 1fr)); gap: 12px`
        let cols = (((body_w - 48.) + 12.) / (138. + 12.)).floor().clamp(2., 5.) as u16;
        let fallback = palette();
        let cards = choices.into_iter().map(|id| {
            let look = if id == "secret" { secret_look() } else { id };
            let p = palette_of(look).unwrap_or(fallback);
            let name = theme_name(id, custom.as_ref());
            theme_card(id, name, p, id == current, cx)
        });
        s = s.child(
            row_wide_first(L!("Тема окна"), L!("Цвета всего приложения. Маскот в заголовке тоже переключает их по кругу."))
                .child(div().grid().grid_cols(cols).gap(px(12.)).children(cards)),
        );

        let hint = match &custom {
            Some(t) => L!("Загружена «{0}».", t.name),
            None => L!("JSON с цветами и, если хочешь, картинкой фона."),
        };
        let more = self.more(
            "customThemeMore",
            L!("Начать проще всего с готовой: надень похожую тему, нажми «Сохранить в файл», поменяй цвета в JSON и загрузи обратно. Тема с нечитаемым текстом не загрузится, приложение скажет почему."),
            cx,
        );
        let is_custom = current == "custom";
        let mut buttons = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.))
            .child(btn("themeLoadBtn", Btn::Plain, Size::Sm, Some("upload_file"), L!("Загрузить…")).on_click(cx.listener(|this, _, _, cx| this.load_custom_theme(cx))))
            .child(btn("themeSaveBtn", Btn::Plain, Size::Sm, Some("download"), L!("Сохранить в файл")).on_click(cx.listener(move |this, _, _, cx| this.save_custom_theme(is_custom, cx))));
        if custom.is_some() {
            buttons = buttons.child(btn("themeDropBtn", Btn::Plain, Size::Sm, Some("delete"), L!("Убрать")).on_click(cx.listener(move |this, _, _, cx| this.drop_custom_theme(is_custom, cx))));
        }
        s = s.child(row_more(L!("Своя тема из файла"), hint, Some(more)).child(buttons));
        s
    }

    /// ui/theme.ts wearTheme: the mascot spins to the theme picked in Settings or by its click.
    pub fn wear_theme(&mut self, id: String, cx: &mut Context<Self>) {
        if id != self.settings.theme {
            self.spin_then(move |this, cx| this.put_on_theme(id, cx), cx);
        }
    }

    /// ui/theme.ts applyTheme: put a theme on at once and keep it in settings.
    pub fn put_on_theme(&mut self, id: String, cx: &mut Context<Self>) {
        if id == "secret" || id == "rainbow" {
            crate::theme::set_hue(0);
        }
        crate::theme::set_theme(&id);
        self.settings.theme = id.clone();
        self.call("settings:set", vec![json!("theme"), json!(id)], cx, |_, _, _| {});
        cx.notify();
    }

    /// ui/theme-menu.ts loadTheme: pick a JSON file, validate it, store and wear it.
    pub(super) fn load_custom_theme(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async { rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() })
                .await;
            let Some(path) = picked else { return };
            let read = cx
                .background_executor()
                .spawn(async move {
                    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
                    if meta.len() > MAX_THEME_BYTES {
                        return Err(L!("Файл больше 5 МБ: это не тема"));
                    }
                    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    parse_theme(&text).map_err(|e| L!("Тема не подходит: {0}", e))
                })
                .await;
            let _ = this.update(cx, |this, cx| match read {
                Ok(theme) => {
                    let name = theme.name.clone();
                    set_custom_palette(Some(theme.palette));
                    store_custom_theme(Some(&theme));
                    this.set_ui.custom_theme = Some(theme);
                    this.put_on_theme("custom".into(), cx);
                    this.toast(L!("Тема «{0}» надета", name), ToastKind::Ok, cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        })
        .detach();
    }

    /// ui/theme-menu.ts saveTheme: save the custom theme, or the current palette to start one from.
    pub(super) fn save_custom_theme(&mut self, is_custom: bool, cx: &mut Context<Self>) {
        let (name, pal, bg) = if is_custom
            && let Some(t) = self.set_ui.custom_theme.as_ref()
        {
            (t.name.clone(), t.palette, t.background.clone())
        } else {
            (L!("Моя тема"), palette(), None)
        };
        let filename: String = name
            .chars()
            .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
            .collect();
        let body = format_theme_file(&name, pal, bg.as_deref());
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let Some(path) = rfd::FileDialog::new().set_file_name(format!("{filename}.json")).add_filter("JSON", &["json"]).save_file() else {
                        return Ok(false);
                    };
                    std::fs::write(path, body).map(|()| true).map_err(|e| e.to_string())
                })
                .await;
            if let Err(e) = res {
                let _ = this.update(cx, |this, cx| this.toast(e, ToastKind::Error, cx));
            }
        })
        .detach();
    }

    /// ui/theme-menu.ts dropTheme: forget the custom theme; fall back to Ursa if worn.
    pub(super) fn drop_custom_theme(&mut self, is_custom: bool, cx: &mut Context<Self>) {
        self.set_ui.custom_theme = None;
        set_custom_palette(None);
        store_custom_theme(None);
        if is_custom {
            self.put_on_theme("ursa".into(), cx);
        } else {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hero_themes_carry_their_full_names() {
        assert_eq!(theme_name("brew", None), "Brewmaster");
        assert_eq!(theme_name("fura", None), "Nature's Prophet");
        assert_eq!(theme_name("storm", None), "Storm Spirit");
        assert_eq!(theme_name("bh", None), "Bounty Hunter");
        assert_eq!(theme_name("sunset", None), L!("Закат"));
        assert_eq!(theme_name("rgb", None), "RGB");
    }

    #[test]
    fn theme_choices_order_matches_web() {
        let base = theme_choices(false, false, false, false);
        assert_eq!(base.len(), 14);
        assert_eq!(base[0], "ursa");
        assert_eq!(base[7], "axe");
        assert_eq!(base[8], "sunset");
        assert_eq!(base[13], "toxic");
        let full = theme_choices(true, true, true, true);
        assert_eq!(&full[14..], &["custom", "secret", "blood", "winter"]);
    }

    #[test]
    fn the_mascot_round_skips_the_apps_own_themes() {
        assert_eq!(theme_round(false, false, false, false), HERO_THEMES.to_vec());
        let full = theme_round(true, true, false, true);
        assert_eq!(&full[8..], &["secret", "winter", "custom"]);
    }

    #[test]
    fn custom_theme_round_trips_and_rejects_low_contrast() {
        let p = palette_of("ursa").unwrap();
        let json = format_theme_file("Midnight", p, None);
        let parsed = parse_theme(&json).expect("ursa palette must clear WCAG checks");
        assert_eq!(parsed.name, "Midnight");
        assert_eq!(format_hex(parsed.palette.primary), format_hex(p.primary));

        // unreadable: on-surface identical to surface
        let broken = json.replace(&format_hex(p.on_surface), &format_hex(p.surface));
        assert!(parse_theme(&broken).is_err());
    }
}
