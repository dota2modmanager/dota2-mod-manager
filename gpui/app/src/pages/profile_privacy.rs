//! The profile's settings tab (renderer/profile/ProfilePrivacy.tsx, ProfileLinks.tsx, privacy.ts,
//! links.ts): who sees what, the links under the name and their editor, and beside them the profile
//! as other people would see it. Saved at once into the app's settings; the choice goes to the
//! account service as views/profile.ts syncChoice does.

use gpui::{div, img, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};
use serde_json::{json, Value};

use super::profile::{grid_cols_fit, head_wash, json_u64, role_pill};
use super::profile_badges::{badge, featured_row, tier_title};
use super::widgets::{btn, toggle_sw, Btn, Size};
use crate::feel::Lit;
use crate::icons::icon;
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{L, Shell};

pub const SECTIONS: [&str; 7] = ["works", "badges", "links", "presets", "likes", "follows", "stats"];

/// privacy.ts DEFAULT_PRIVACY: closed, and once opened the work and the badges are shown.
pub fn default_show() -> [bool; 7] {
    [true, true, true, true, false, false, false]
}

#[derive(Clone, PartialEq)]
pub struct Privacy {
    pub public: bool,
    pub show: [bool; 7],
}

impl Default for Privacy {
    fn default() -> Self {
        Privacy { public: false, show: default_show() }
    }
}

/// privacy.ts readPrivacy: the stored value, or the default for anything missing or not of shape.
pub fn read_privacy(raw: &Value) -> Privacy {
    let mut p = Privacy { public: raw["profile"].as_str() == Some("public"), show: default_show() };
    for (i, s) in SECTIONS.iter().enumerate() {
        if let Some(b) = raw["show"][s].as_bool() {
            p.show[i] = b;
        }
    }
    p
}

/// privacy.ts visibleSections: none while the profile is closed.
pub fn visible_sections(p: &Privacy) -> Vec<&'static str> {
    if !p.public {
        return vec![];
    }
    SECTIONS.iter().copied().zip(p.show.iter()).filter(|(_, on)| **on).map(|(s, _)| s).collect()
}

pub fn privacy_json(p: &Privacy) -> Value {
    let mut show = serde_json::Map::new();
    for (s, on) in SECTIONS.iter().zip(p.show.iter()) {
        show.insert((*s).to_string(), json!(on));
    }
    json!({ "profile": if p.public { "public" } else { "private" }, "show": show })
}

pub const MAX_LINKS: usize = 8;

/// links.ts LINK_KINDS: the services, their hosts and what a bare nickname turns into.
pub struct LinkKind {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub hosts: &'static [&'static str],
    pub hint: &'static str,
    /// the base a bare name is put after, when the service takes one
    pub named: Option<&'static str>,
}

pub const LINK_KINDS: &[LinkKind] = &[
    LinkKind { id: "github", label: "GitHub", icon: "code", hosts: &["github.com"], hint: "github.com/name", named: Some("https://github.com/") },
    LinkKind { id: "telegram", label: "Telegram", icon: "send", hosts: &["t.me", "telegram.me"], hint: "@name", named: Some("https://t.me/") },
    LinkKind { id: "steam", label: "Steam", icon: "sports_esports", hosts: &["steamcommunity.com"], hint: "steamcommunity.com/id/name", named: None },
    LinkKind { id: "discord", label: "Discord", icon: "forum", hosts: &["discord.com", "discord.gg"], hint: "discord.gg/invite", named: None },
    LinkKind { id: "youtube", label: "YouTube", icon: "smart_display", hosts: &["youtube.com", "youtu.be"], hint: "@channel", named: Some("https://www.youtube.com/@") },
    LinkKind { id: "twitch", label: "Twitch", icon: "live_tv", hosts: &["twitch.tv"], hint: "twitch.tv/name", named: Some("https://www.twitch.tv/") },
    LinkKind { id: "vk", label: "VK", icon: "group", hosts: &["vk.com", "vk.ru"], hint: "vk.com/name", named: Some("https://vk.com/") },
    LinkKind { id: "site", label: "", icon: "language", hosts: &[], hint: "https://…", named: None },
];

pub fn link_kind(id: &str) -> Option<&'static LinkKind> {
    LINK_KINDS.iter().find(|k| k.id == id)
}

pub fn kind_label(k: &LinkKind) -> String {
    if k.label.is_empty() { L!("Сайт") } else { k.label.to_string() }
}

/// links.ts NAME: what a bare nickname may hold.
fn name_ok(n: &str) -> bool {
    (2..=64).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// links.ts normalizeLink: what was typed as the address the profile keeps, or the reason it will
/// not do. Steam and Discord take their own shapes of id (links.ts fromName).
pub fn normalize_link(type_id: &str, input: &str) -> Result<String, &'static str> {
    let kind = link_kind(type_id).ok_or("name")?;
    let raw = input.trim();
    if raw.is_empty() {
        return Err("empty");
    }
    let bare = raw.strip_prefix('@').unwrap_or(raw);
    let has_scheme = raw.split("://").next().is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic())) && raw.contains("://");
    if !has_scheme && !raw.contains('/') && !raw.contains('.') {
        let url = match type_id {
            "steam" => {
                if bare.len() == 17 && bare.bytes().all(|b| b.is_ascii_digit()) {
                    Some(format!("https://steamcommunity.com/profiles/{bare}"))
                } else if name_ok(bare) {
                    Some(format!("https://steamcommunity.com/id/{bare}"))
                } else {
                    None
                }
            }
            "discord" => {
                if (17..=20).contains(&bare.len()) && bare.bytes().all(|b| b.is_ascii_digit()) {
                    Some(format!("https://discord.com/users/{bare}"))
                } else {
                    None
                }
            }
            _ => kind.named.filter(|_| name_ok(bare)).map(|base| format!("{base}{bare}")),
        };
        return url.ok_or("name");
    }
    let full = if has_scheme { raw.to_string() } else { format!("https://{raw}") };
    let Some(rest) = full.strip_prefix("https://") else { return Err("scheme") };
    if rest.is_empty() || rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("scheme");
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains('@') {
        return Err("scheme");
    }
    let host = host.to_lowercase();
    let on_host = kind.hosts.is_empty() || kind.hosts.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")));
    if !on_host {
        return Err("host");
    }
    if full.len() > 300 {
        return Err("name");
    }
    Ok(full)
}

/// links.ts readLinks: known services, https, at most MAX_LINKS, no repeats.
pub fn read_links(raw: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for l in raw.as_array().into_iter().flatten() {
        let (Some(t), Some(u)) = (l["type"].as_str(), l["url"].as_str()) else { continue };
        if link_kind(t).is_none() {
            continue;
        }
        if let Ok(url) = normalize_link(t, u) && !out.iter().any(|(_, o)| *o == url) {
            out.push((t.to_string(), url));
        }
        if out.len() == MAX_LINKS {
            break;
        }
    }
    out
}

/// links.ts shortLink: the address without the scheme and the trailing slash.
pub fn short_link(url: &str) -> String {
    url.strip_prefix("https://").unwrap_or(url).strip_prefix("www.").unwrap_or(url.strip_prefix("https://").unwrap_or(url)).trim_end_matches('/').to_string()
}

/// server.ts toChoice: the settings as the account service keeps them.
pub fn to_choice(p: &Privacy, links: &[(String, String)], works: &[String], badges: &[String]) -> Value {
    let mut show = serde_json::Map::new();
    for (s, on) in SECTIONS.iter().zip(p.show.iter()) {
        show.insert((*s).to_string(), json!(on));
    }
    json!({
        "visibility": if p.public { "public" } else { "private" },
        "show": show,
        "links": links.iter().map(|(t, u)| json!({ "type": t, "url": u })).collect::<Vec<_>>(),
        "pinned": { "works": works, "badges": badges },
    })
}

/// server.ts sameChoice: whether the service already holds this choice.
pub fn same_choice(server: &Value, local: &Value) -> bool {
    if server.is_null() || server["visibility"] != local["visibility"] {
        return false;
    }
    for s in SECTIONS {
        if server["show"][s].as_bool().unwrap_or(false) != local["show"][s].as_bool().unwrap_or(false) {
            return false;
        }
    }
    let pairs = |v: &Value| -> Vec<(String, String)> {
        v.as_array().into_iter().flatten().map(|l| (l["type"].as_str().unwrap_or("").to_string(), l["url"].as_str().unwrap_or("").to_string())).collect()
    };
    pairs(&server["links"]) == pairs(&local["links"])
        && server["pinned"]["works"] == local["pinned"]["works"]
        && server["pinned"]["badges"] == local["pinned"]["badges"]
}

/// ProfilePrivacy.tsx SECTION: each section's word, glyph and what it holds.
fn section_text(s: &str) -> (String, &'static str, String) {
    match s {
        "works" => (L!("Мои работы"), "palette", L!("Моды в каталоге под твоим именем")),
        "badges" => (L!("Значки"), "military_tech", L!("Вся полка; три у ника видны всегда")),
        "links" => (L!("Ссылки"), "link", L!("GitHub, Telegram, Steam и другие под ником")),
        "presets" => (L!("Пресеты"), "bookmarks", L!("Опубликованные пресеты")),
        "likes" => (L!("Понравилось"), "favorite", L!("Моды с твоим лайком")),
        "follows" => (L!("Подписки"), "group", L!("Авторы в твоих подписках")),
        _ => (L!("Статистика"), "insights", L!("Чем пользуешься чаще всего и что стоит")),
    }
}

impl Shell {
    pub(super) fn privacy_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let privacy = read_privacy(&self.profile.settings_raw["profilePrivacy"]);
        let links = read_links(&self.profile.settings_raw["profileLinks"]);
        let open = privacy.public;
        let role = self.profile_role_colour();
        let cloud = self.profile_cloud();
        let cols = grid_cols_fit(content_w, 340., 12., 2);
        let switches: Vec<AnyElement> = SECTIONS
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let (label, ic, about) = section_text(s);
                let on = privacy.show[i];
                let key = *s;
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .py(px(8.))
                    .when(i > 0, |d| d.border_t_1().border_color(border()))
                    .when(!open, |d| d.opacity(0.5))
                    .child(icon(ic, 16.).text_color(muted()))
                    .child(
                        div().flex_1().min_w_0().flex().flex_col()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                            .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(about)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("privacy-{key}")))
                            .cursor_pointer()
                            .child(toggle_sw(on, false))
                            .when(open, |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    let mut p = read_privacy(&this.profile.settings_raw["profilePrivacy"]);
                                    p.show[i] = !p.show[i];
                                    this.profile_save_setting("profilePrivacy", privacy_json(&p), cx);
                                }))
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .grid()
            .grid_cols(cols)
            .gap(px(12.))
            .items_start()
            .child(
                div().min_w_0().flex().flex_col().gap(px(12.))
                    .child(self.links_editor(&links, cx))
                    .child(
                        div().flex().flex_col().items_start().gap_3().py_4().px(px(24.)).border_1().border_color(border()).rounded(px(RADIUS_MD)).bg(surface())
                            .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(L!("Кто видит профиль")))
                            .child(
                                div().grid().grid_cols(2).gap(px(8.)).w_full()
                                    .child(self.privacy_level(true, "public", L!("Открыт"), L!("Ник в пресетах и у модов кликабельный, другие видят выбранные разделы"), open, role, cx))
                                    .child(self.privacy_level(false, "lock", L!("Закрыт"), L!("Видны только ник, аватар, роль и три значка у ника"), !open, role, cx)),
                            )
                            .child(div().mt(px(8.)).text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(muted()).child(L!("Что показывать в открытом профиле")))
                            .child(div().w_full().flex().flex_col().children(switches))
                            .child(
                                div().flex().items_start().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint())
                                    .child(icon("info", 16.))
                                    .child(div().flex_1().min_w_0().child(if cloud {
                                        L!("Сохраняется сразу и уходит на сервер каталога: так тебя увидят другие.")
                                    } else {
                                        L!("Сохраняется сразу. Чтобы другие увидели профиль, войди через сервер Dota2PornFx.")
                                    })),
                            ),
                    ),
            )
            .child(self.privacy_preview(&privacy, &links, cx))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn privacy_level(&self, public: bool, ic: &'static str, title: String, about: String, on: bool, role: gpui::Rgba, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(if public { "profileLevelPublic" } else { "profileLevelPrivate" })
            .flex_1()
            .flex()
            .items_start()
            .gap(px(12.))
            .p(px(12.))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(if on { role } else { border() })
            .bg(if on { alpha(role, 0.12) } else { gpui::rgba(0x00000000) })
            .cursor_pointer()
            .lit(gpui::rgba(0), Some(border_strong()))
            .child(icon(ic, 24.).text_color(role))
            .child(
                div().flex().flex_col().gap(px(2.)).min_w_0()
                    .child(div().font_weight(FontWeight::BOLD).child(title))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(about)),
            )
            .when(!on, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    let mut p = read_privacy(&this.profile.settings_raw["profilePrivacy"]);
                    p.public = public;
                    this.profile_save_setting("profilePrivacy", privacy_json(&p), cx);
                }))
            })
            .into_any_element()
    }

    /// ProfileLinks.tsx LinksEditor: one service and an address or a nickname at a time.
    fn links_editor(&mut self, links: &[(String, String)], cx: &mut Context<Self>) -> AnyElement {
        let role = self.profile_role_colour();
        let full = links.len() >= MAX_LINKS;
        let type_id = self.profile.link_type.clone();
        let kind = link_kind(&type_id).unwrap_or(&LINK_KINDS[0]);
        let error = self.profile.link_error.clone();
        let input = self.profile_link_input(cx);
        let rows: Vec<AnyElement> = links
            .iter()
            .enumerate()
            .map(|(i, (t, url))| {
                let k = link_kind(t).unwrap_or(&LINK_KINDS[7]);
                let up = i > 0;
                let (mv, rm) = (i, i);
                let open_url = url.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(8.))
                    .when(i > 0, |d| d.border_t_1().border_color(border()))
                    .child(icon(k.icon, 16.).text_color(role))
                    .child(
                        div().flex_1().min_w_0().flex().flex_col()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(kind_label(k)))
                            .child(
                                div()
                                    .id(SharedString::from(format!("linkOpen-{i}")))
                                    .text_size(px(TEXT_XS))
                                    .text_color(muted())
                                    .truncate()
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(text()).underline())
                                    .child(short_link(url))
                                    .on_click(move |_, _, _| {
                                        if open_url.starts_with("https://") {
                                            let _ = crate::backend::open_with_system(&open_url);
                                        }
                                    }),
                            ),
                    )
                    .when(up, |d| {
                        d.child(
                            div().id(SharedString::from(format!("linkUp-{i}"))).size(px(24.)).flex().items_center().justify_center().rounded_full().cursor_pointer()
                                .text_color(muted()).hover(|s| s.text_color(text())).lit(surface_hover(), None)
                                .child(icon("arrow_upward", 14.))
                                .on_click(cx.listener(move |this, _, _, cx| this.profile_move_link(mv, -1, cx))),
                        )
                    })
                    .child(
                        div().id(SharedString::from(format!("linkRm-{i}"))).size(px(24.)).flex().items_center().justify_center().rounded_full().cursor_pointer()
                            .text_color(muted()).hover(|s| s.text_color(text())).lit(surface_hover(), None)
                            .child(icon("close", 14.))
                            .on_click(cx.listener(move |this, _, _, cx| this.profile_remove_link(rm, cx))),
                    )
                    .into_any_element()
            })
            .collect();
        let choices: Vec<super::widgets::Choice> = LINK_KINDS.iter().map(|k| super::widgets::Choice { value: k.id.to_string(), label: kind_label(k) }).collect();
        div()
            .flex().flex_col().items_start().gap_3().py_4().px(px(24.)).border_1().border_color(border()).rounded(px(RADIUS_MD)).bg(surface())
            .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(L!("Ссылки")))
            .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("GitHub, Telegram, Steam и другие: появятся под ником в профиле. До {0}.", MAX_LINKS)))
            .when(!rows.is_empty(), |d| d.child(div().w_full().flex().flex_col().children(rows)))
            .when(full, |d| d.child(div().text_size(px(TEXT_SM)).text_color(faint()).child(L!("Больше {0} ссылок не поместится.", MAX_LINKS))))
            .when(!full, |d| {
                d.child(
                    div().w_full().flex().items_center().gap(px(8.)).flex_wrap()
                        .child(self.dropdown("profileLinkType", kind.icon, &type_id, None, Some(kind_label(kind)), choices, |this, v, cx| {
                            this.profile.link_type = v;
                            this.profile.link_error = String::new();
                            cx.notify();
                        }, cx))
                        .child(
                            div().flex_1().min_w(px(180.)).h(px(32.)).px_3().flex().items_center().rounded(px(RADIUS_XS))
                                .bg(bg_elev()).border_1().border_color(if error.is_empty() { border() } else { danger() })
                                .child(input),
                        )
                        .child(
                            btn("profileLinkAdd", Btn::Plain, Size::Sm, Some("add_link"), L!("Добавить"))
                                .on_click(cx.listener(|this, _, _, cx| this.profile_add_link(cx))),
                        ),
                )
            })
            .when(!error.is_empty(), |d| {
                d.child(div().flex().items_center().gap(px(8.)).text_size(px(TEXT_SM)).text_color(danger()).child(icon("error", 16.)).child(error))
            })
            .into_any_element()
    }

    /// ProfilePrivacy.tsx Preview: the profile as somebody else would open it, by the choice made.
    fn privacy_preview(&mut self, privacy: &Privacy, links: &[(String, String)], cx: &mut Context<Self>) -> AnyElement {
        let shown = visible_sections(privacy);
        let hidden: Vec<String> = SECTIONS.iter().filter(|s| !shown.contains(s)).map(|s| section_text(s).0).collect();
        let role = self.profile_role_colour();
        let tab: String = self.profile.preview_tab.clone().filter(|t| shown.iter().any(|s| s == t)).or_else(|| shown.first().map(|s| s.to_string())).unwrap_or_else(|| "works".to_string());
        let acc_name = self.profile.settings_raw["account"]["username"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let avatar = crate::previews::from_data_uri(self.profile.settings_raw["account"]["avatar"].as_str().unwrap_or(""));
        let label = self.profile.settings_raw["account"]["label"].as_str().filter(|s| !s.is_empty() && self.profile_cloud()).map(str::to_string);
        let badges = self.profile_badges_now();
        let events = self.profile_events();
        let featured = super::profile_badges::featured_items(&badges, &events, &self.profile.pinned_badges);
        let mini_tabs: Vec<AnyElement> = shown
            .iter()
            .map(|s| {
                let (label, ic, _) = section_text(s);
                let on = *s == tab.as_str();
                let key = *s;
                div()
                    .id(SharedString::from(format!("miniTab-{s}")))
                    .flex().items_center().gap(px(5.)).py(px(6.)).px(px(10.))
                    .border_b_2().border_color(if on { role } else { gpui::rgba(0x00000000) })
                    .text_size(px(TEXT_XS)).cursor_pointer()
                    .text_color(if on { text() } else { muted() })
                    .child(icon(ic, 15.))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile.preview_tab = Some(key.to_string());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let body = self.mini_body(&tab, cx);
        let hidden_line = if shown.is_empty() {
            L!("Видны только ник, аватар, роль и три значка у ника")
        } else if hidden.is_empty() {
            L!("Видны все разделы")
        } else {
            L!("Скрыто от других: {0}", hidden.join(", "))
        };
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(L!("Так тебя увидят другие")))
            .child(
                div().flex().flex_col().rounded(px(RADIUS_MD)).overflow_hidden().border_1().border_color(mix(role, 0.4, border())).bg(surface())
                    .child(
                        div().relative().flex().items_center().gap(px(12.)).p(px(16.))
                            .child(head_wash(role, 0.))
                            .child(
                                div().relative().size(px(56.)).flex_none().rounded_full().overflow_hidden().bg(surface_hover())
                                    .flex().items_center().justify_center()
                                    .shadow(vec![shadow_of(alpha(role, 0.5), 0., 0., 14.)])
                                    .border(px(3.)).border_color(role)
                                    .children(avatar.clone().map(|a| img(a).size_full().object_fit(gpui::ObjectFit::Cover)))
                                    .when(avatar.is_none(), |d| d.child(icon("person", 30.).text_color(muted()))),
                            )
                            .child(
                                div().relative().flex_1().min_w_0().flex().flex_col().items_start().gap(px(6.))
                                    .child(
                                        div().flex().items_center().gap(px(8.)).flex_wrap()
                                            .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(acc_name.unwrap_or_else(|| L!("Профиль"))))
                                            // ProfilePrivacy.tsx: Badge size 20, EventBadge size="sm" (30)
                                            .children(featured_row(&featured, 20., 30.)),
                                    )
                                    .when_some(label, |d, l| d.child(role_pill(&l, role)))
                                    .when(shown.contains(&"links"), |d| d.children(self.link_buttons(links, role, None, cx))),
                            ),
                    )
                    .when(!shown.is_empty(), |d| {
                        d.child(div().flex().flex_wrap().gap(px(4.)).pt(px(8.)).px(px(16.)).border_t_1().border_color(border()).children(mini_tabs))
                            .child(div().min_h(px(96.)).p(px(16.)).border_t_1().border_color(border()).child(body))
                    })
                    .when(shown.is_empty(), |d| {
                        d.child(
                            div().flex().items_center().justify_center().gap(px(8.)).py(px(20.)).px(px(16.)).border_t_1().border_color(border()).text_color(muted())
                                .child(icon("lock", 18.).text_color(role))
                                .child(L!("Профиль закрыт")),
                        )
                    }),
            )
            .child(
                div().flex().items_start().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint())
                    .child(icon("visibility_off", 16.))
                    .child(div().flex_1().min_w_0().child(hidden_line)),
            )
            .into_any_element()
    }

    /// ProfilePrivacy.tsx MiniBody: what the selected tab would show, a little of it.
    fn mini_body(&mut self, section: &str, cx: &mut Context<Self>) -> AnyElement {
        let empty = |t: String| div().py(px(12.)).text_size(px(TEXT_SM)).text_color(muted()).text_center().child(t).into_any_element();
        match section {
            "works" => {
                let own = self.profile_own_mods();
                let pins = super::profile_works::read_pins(&self.profile.settings_raw["profilePinned"]);
                let (pinned, rest) = super::profile_works::pinned_first(&own, &pins);
                let mods: Vec<_> = pinned.into_iter().chain(rest).take(3).collect();
                if mods.is_empty() {
                    return empty(L!("В каталоге пока нет модов под твоим именем"));
                }
                self.mini_mods(&mods, cx)
            }
            "likes" => {
                let liked = self.profile_liked_mods();
                if liked.is_empty() {
                    return empty(L!("Лайков пока нет"));
                }
                self.mini_mods(&liked.iter().take(3).cloned().collect::<Vec<_>>(), cx)
            }
            "badges" => {
                let badges = self.profile_badges_now();
                let earned: Vec<_> = badges.iter().filter(|b| b.tier > 0).collect();
                if earned.is_empty() {
                    return empty(L!("Значков пока нет"));
                }
                div().flex().flex_wrap().gap(px(12.)).children(earned.iter().map(|b| {
                    div().flex().flex_col().items_center().gap(px(6.)).pt(px(8.))
                        .child(badge(b.def.icon, b.tier, 34.))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(tier_title(b)))
                        .into_any_element()
                })).into_any_element()
            }
            "links" => {
                let links = read_links(&self.profile.settings_raw["profileLinks"]);
                let role = self.profile_role_colour();
                self.link_buttons(&links, role, None, cx).unwrap_or_else(|| empty(L!("Ссылок пока нет")))
            }
            "presets" => {
                let published = self.profile_published();
                if published.is_empty() {
                    return empty(L!("Опубликованных пресетов пока нет."));
                }
                div().flex().flex_col().gap(px(6.)).children(published.iter().take(4).map(|p| {
                    div().flex().items_center().gap(px(8.)).text_size(px(TEXT_SM))
                        .child(icon("bookmarks", 16.).text_color(self.profile_role_colour()))
                        .child(div().flex_1().truncate().child(p["name"].as_str().unwrap_or("").to_string()))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(format!("{} / {}", json_u64(&p["likes"]), json_u64(&p["dislikes"]))))
                        .into_any_element()
                })).into_any_element()
            }
            "follows" => {
                let follows = self.profile_following();
                if follows.is_empty() {
                    return empty(L!("Подписок пока нет"));
                }
                div().flex().flex_col().gap(px(6.)).children(follows.iter().take(4).map(|(name, mods, _)| {
                    div().flex().items_center().gap(px(8.)).text_size(px(TEXT_SM))
                        .child(icon("person", 16.).text_color(self.profile_role_colour()))
                        .child(div().flex_1().truncate().child(name.clone()))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Модов: {0}", mods)))
                        .into_any_element()
                })).into_any_element()
            }
            _ => {
                let stats = self.profile.stats.clone().unwrap_or(Value::Null);
                let installed = self.profile_installed_count();
                div().grid().grid_cols(3).gap(px(8.)).children([
                    (installed, L!("Установлено модов")),
                    (json_u64(&stats["launches"]), L!("Запуски игры")),
                    (stats["playedHours"].as_f64().unwrap_or(0.).round() as u64, L!("Часы в Dota")),
                ].map(|(n, label)| {
                    div().flex().flex_col().gap(px(2.)).py(px(8.)).px(px(12.)).rounded(px(RADIUS_SM)).bg(surface_hover())
                        .child(div().text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(n.to_string()))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(label))
                        .into_any_element()
                })).into_any_element()
            }
        }
    }

    fn mini_mods(&mut self, mods: &[crate::data::ModCard], cx: &mut Context<Self>) -> AnyElement {
        div().grid().grid_cols(3).gap(px(8.)).children(mods.iter().map(|m| {
            div().min_w_0().flex().flex_col().gap(px(4.))
                .child(div().w_full().aspect_ratio(16. / 9.).rounded(px(RADIUS_SM)).overflow_hidden().bg(surface_hover()).child(self.cover_in(m.preview.as_deref(), RADIUS_SM, cx)))
                .child(div().text_size(px(TEXT_XS)).font_weight(FontWeight::BOLD).truncate().child(m.name.clone()))
                .into_any_element()
        })).into_any_element()
    }

    /// ProfileLinks.tsx LinkButtons: small buttons under the name, each opens in the browser.
    /// Returns None when empty so the caller does not add a phantom flex gap.
    pub(super) fn link_buttons(&mut self, links: &[(String, String)], role: gpui::Rgba, live: Option<&'static str>, cx: &mut Context<Self>) -> Option<AnyElement> {
        if links.is_empty() {
            return None;
        }
        Some(
            div().flex().flex_wrap().gap(px(4.)).children(links.iter().map(|(t, url)| {
                let k = link_kind(t).unwrap_or(&LINK_KINDS[7]);
                let url = url.clone();
                let d = div()
                    .flex().items_center().gap(px(5.)).py(px(2.)).pl(px(7.)).pr(px(10.))
                    .rounded_full().border_1().border_color(border())
                    .bg(alpha(surface_hover(), 0.7))
                    .text_size(px(TEXT_XS))
                    .child(icon(k.icon, 15.).text_color(role))
                    .child(kind_label(k));
                if let Some(prefix) = live {
                    d.id(SharedString::from(format!("lnk-{prefix}-{url}"))).cursor_pointer()
                        .lit(gpui::rgba(0), Some(role))
                        .on_click(cx.listener(move |_, _, _, _| {
                            if url.starts_with("https://") {
                                let _ = crate::backend::open_with_system(&url);
                            }
                        }))
                        .into_any_element()
                } else {
                    d.into_any_element()
                }
            })).into_any_element(),
        )
    }

    fn profile_link_input(&mut self, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(i) = &self.profile.link_input {
            return i.clone();
        }
        let hint = link_kind(&self.profile.link_type).map(|k| k.hint).unwrap_or("https://…");
        let i = cx.new(|cx| TextInput::new(hint, cx));
        self.profile.link_input = Some(i.clone());
        i
    }

    /// ProfileLinks.tsx add: normalize, refuse a repeat, save at once.
    fn profile_add_link(&mut self, cx: &mut Context<Self>) {
        let text = self.profile.link_input.as_ref().map(|i| i.read(cx).text().to_string()).unwrap_or_default();
        let type_id = self.profile.link_type.clone();
        let mut links = read_links(&self.profile.settings_raw["profileLinks"]);
        match normalize_link(&type_id, &text) {
            Err(e) => {
                self.profile.link_error = match e {
                    "empty" => L!("Впиши адрес или ник"),
                    "scheme" => L!("Нужна ссылка https://"),
                    "host" => L!("Это не адрес выбранного сервиса"),
                    _ => L!("Такой ник не подходит: впиши ссылку целиком"),
                };
            }
            Ok(url) => {
                if links.iter().any(|(_, u)| *u == url) {
                    self.profile.link_error = L!("Эта ссылка уже есть");
                } else {
                    links.push((type_id, url));
                    self.profile.link_error = String::new();
                    if let Some(i) = &self.profile.link_input {
                        i.update(cx, |i, cx| i.set_text("", cx));
                    }
                    self.profile_save_links(links, cx);
                }
            }
        }
        cx.notify();
    }

    fn profile_remove_link(&mut self, i: usize, cx: &mut Context<Self>) {
        let mut links = read_links(&self.profile.settings_raw["profileLinks"]);
        if i < links.len() {
            links.remove(i);
            self.profile_save_links(links, cx);
        }
    }

    fn profile_move_link(&mut self, i: usize, by: i64, cx: &mut Context<Self>) {
        let mut links = read_links(&self.profile.settings_raw["profileLinks"]);
        if i >= links.len() {
            return;
        }
        let to = (i as i64 + by).clamp(0, links.len() as i64 - 1) as usize;
        if to != i {
            let l = links.remove(i);
            links.insert(to, l);
            self.profile_save_links(links, cx);
        }
    }

    fn profile_save_links(&mut self, links: Vec<(String, String)>, cx: &mut Context<Self>) {
        let v = Value::Array(links.into_iter().map(|(t, u)| json!({ "type": t, "url": u })).collect());
        self.profile_save_setting("profileLinks", v, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_profile_is_closed_and_opens_with_work_and_badges() {
        let p = read_privacy(&Value::Null);
        assert!(!p.public && visible_sections(&p).is_empty());
        let p = read_privacy(&json!({ "profile": "public" }));
        assert_eq!(visible_sections(&p), vec!["works", "badges", "links", "presets"]);
        let p = read_privacy(&json!({ "profile": "public", "show": { "likes": true, "works": false } }));
        assert_eq!(visible_sections(&p), vec!["badges", "links", "presets", "likes"]);
    }

    #[test]
    fn a_nickname_becomes_its_services_address_and_a_foreign_host_is_refused() {
        assert_eq!(normalize_link("github", "h6rd"), Ok("https://github.com/h6rd".into()));
        assert_eq!(normalize_link("telegram", "@name"), Ok("https://t.me/name".into()));
        assert_eq!(normalize_link("steam", "76561198000000000"), Ok("https://steamcommunity.com/profiles/76561198000000000".into()));
        assert_eq!(normalize_link("steam", "name"), Ok("https://steamcommunity.com/id/name".into()));
        assert_eq!(normalize_link("discord", "123456789012345678"), Ok("https://discord.com/users/123456789012345678".into()));
        assert_eq!(normalize_link("github", "https://evil.example/a"), Err("host"));
        assert_eq!(normalize_link("site", "http://example.com"), Err("scheme"));
        assert_eq!(normalize_link("site", "example.com"), Ok("https://example.com".into()));
        assert_eq!(normalize_link("github", ""), Err("empty"));
        assert_eq!(normalize_link("github", "bad name!"), Err("name"));
        assert_eq!(normalize_link("github", "https://user@github.com/a"), Err("scheme"));
    }

    #[test]
    fn the_stored_links_keep_their_shape() {
        let raw = json!([
            { "type": "github", "url": "https://github.com/a" },
            { "type": "github", "url": "https://github.com/a" },
            { "type": "nope", "url": "https://github.com/b" },
            { "type": "site", "url": "http://x.com" },
            { "type": "vk", "url": "vk.com/name" }
        ]);
        assert_eq!(read_links(&raw), vec![("github".into(), "https://github.com/a".into()), ("vk".into(), "https://vk.com/name".into())]);
        assert_eq!(short_link("https://www.github.com/a/"), "github.com/a");
    }

    #[test]
    fn the_choice_compares_by_what_it_holds() {
        let p = Privacy::default();
        let links = vec![("github".to_string(), "https://github.com/a".to_string())];
        let local = to_choice(&p, &links, &["heroes/A".into()], &["loved".into()]);
        assert!(same_choice(&local, &local));
        assert!(!same_choice(&Value::Null, &local));
        let mut other = local.clone();
        other["show"]["stats"] = json!(true);
        assert!(!same_choice(&other, &local));
        let mut other = local.clone();
        other["pinned"]["badges"] = json!([]);
        assert!(!same_choice(&other, &local));
    }
}
