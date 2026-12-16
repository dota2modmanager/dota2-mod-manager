//! Settings, "Downloads" (renderer/views/settings.ts, settings/ProxyControl.ts, SettingsScreen.tsx):
//! the download cache and each archive in it, the proxy the app downloads through, beta builds for
//! a tester account, and fetching the catalog again.

use gpui::{div, prelude::*, px, Context, Div, FontWeight, SharedString};
use serde_json::{json, Value};

use super::settings::{fmt_mb, row, row_wide, section};
use super::widgets::{btn, toggle_sw, Btn, Size};
use crate::chrome::ToastKind;
use crate::i18n::plural;
use crate::icons::icon;
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{L, Shell};

impl Shell {
    pub fn settings_downloads(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("download", L!("Загрузки"));

        // the cache: a size, and the two ways to empty it (views/settings.ts clearCache / openCache)
        let size = format!("{} MB", fmt_mb(self.set_ui.cache_bytes));
        s = s.child(
            row(L!("Кэш загрузок"), format!("{size} · {}", L!("Скачанные архивы, чтобы не качать повторно. Удаление ничего не сломает.")))
                .child(btn("openCacheBtn", Btn::Plain, Size::Sm, Some("folder_open"), L!("Показать в папке")).on_click(cx.listener(|this, _, _, cx| this.open_cache_folder(cx))))
                .child(btn("clearCacheBtn", Btn::Plain, Size::Sm, Some("cleaning_services"), L!("Очистить")).on_click(cx.listener(|this, _, _, cx| this.clear_cache(cx)))),
        );

        // each archive, largest first, so one can go without the rest (SettingsScreen.tsx cacheFiles)
        let files = self.set_ui.cache_files.clone();
        if !files.is_empty() {
            let open = self.set_ui.cache_open;
            s = s.child(
                div()
                    .id("cacheFilesToggle")
                    .px(px(18.))
                    .py(px(9.))
                    .border_t_1()
                    .border_color(border())
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .cursor_pointer()
                    .text_size(px(TEXT_SM))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted())
                    .hover(|st| st.text_color(text()))
                    .child(icon(if open { "expand_less" } else { "expand_more" }, 18.))
                    .child(L!("Архивы по одному"))
                    .child(format!("({})", files.len()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_ui.cache_open = !this.set_ui.cache_open;
                        cx.notify();
                    })),
            );
            if open {
                for f in files {
                    let cat = crate::words::cat_name(&f.cat_id, None);
                    let key = f.key.clone();
                    let name = f.name.clone();
                    s = s.child(
                        div()
                            .px(px(18.))
                            .py(px(7.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .border_t_1()
                            .border_color(border())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().min_w_0().truncate().text_size(px(TEXT_SM)).child(name))
                                    .child(div().flex_none().text_size(px(11.)).text_color(faint()).child(cat)),
                            )
                            .child(div().flex_none().text_size(px(TEXT_SM)).text_color(muted()).child(format!("{} MB", fmt_mb(f.bytes))))
                            .child(btn(SharedString::from(format!("cacheRm-{key}")), Btn::Plain, Size::Xs, None, L!("Удалить")).on_click(cx.listener(move |this, _, _, cx| this.remove_cached(key.clone(), cx)))),
                    );
                }
            }
        }

        // the proxy (ProxyControl.ts): a field, test, save, and clear when there is one
        s = s.child(self.proxy_row(cx));

        // beta builds, only for an account the signed list names (SettingsScreen.tsx beta)
        if self.set_ui.beta.eligible {
            let on = self.set_ui.beta.on;
            s = s.child(
                row(L!("Бета-версии"), L!("Твой аккаунт в списке тестеров: приложение будет обновляться до сборок, которых ещё нет у остальных. Выйдешь из Discord, и оно вернётся на обычные.")).child(
                    div()
                        .id("betaToggle")
                        .cursor_pointer()
                        .child(toggle_sw(on, false))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_beta(!on, cx))),
                ),
            );
        }

        s
    }

    /// The catalog: how fresh it is, where it comes from, and the adult mods it hides until asked.
    pub fn settings_catalog(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("grid_view", L!("Каталог"));

        // fetch the catalog again (views/settings.ts refreshCatalog)
        s = s.child(
            row(L!("Обновлён"), crate::data::short_date(self.set_ui.catalog_at / 1000.).unwrap_or_else(|| "—".into()))
                .child(btn("refreshCatBtn", Btn::Plain, Size::Sm, Some("refresh"), L!("Обновить сейчас")).on_click(cx.listener(|this, _, _, cx| {
                    this.load_catalog(true, cx);
                    this.load_catalog_date(cx);
                }))),
        );
        s = s.child(
            row(L!("Источник"), "").child(
                btn("srcLink", Btn::Ghost, Size::Sm, Some("open_in_new"), "github.com/h6rd/Dota2PornFxWeb")
                    .on_click(cx.listener(|this, _, _, cx| this.open_external("https://github.com/h6rd/Dota2PornFxWeb", cx))),
            ),
        );

        // the adult mods (core/adult.ts): hidden until the user says they are 18
        let adult = self.settings.show_adult;
        let n = self.catalog.categories.iter().flat_map(|c| c.mods.iter()).filter(|m| m.adult()).count();
        let hint = if n > 0 {
            L!("{0} с откровенными моделями героев. Включая, ты подтверждаешь, что тебе есть 18 лет.", format!("{n} {}", plural(n as i64, "мод", "мода", "модов")))
        } else {
            L!("Включая, ты подтверждаешь, что тебе есть 18 лет.")
        };
        s = s.child(
            row(L!("Моды 18+"), hint).child(
                div()
                    .id("adultToggle")
                    .cursor_pointer()
                    .child(toggle_sw(adult, false))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.show_adult = !adult;
                        this.call("settings:set", vec![json!("showAdult"), json!(!adult)], cx, move |this, r, cx| match r {
                            Ok(_) => this.load_settings(cx),
                            Err(e) => {
                                this.settings.show_adult = adult;
                                this.toast(e, ToastKind::Error, cx);
                            }
                        });
                    })),
            ),
        );
        s
    }

    fn proxy_row(&mut self, cx: &mut Context<Self>) -> Div {
        if self.set_ui.proxy_input.is_none() {
            let value = self.set_ui.proxy_value.clone();
            let input = cx.new(|cx| TextInput::new("http://127.0.0.1:8080", cx).with_size(13.));
            input.update(cx, |i, cx| i.set_text(&value, cx));
            self.set_ui.proxy_input = Some(input);
        }
        let input = self.set_ui.proxy_input.clone().unwrap();
        let has_value = !input.read(cx).text().trim().is_empty();
        let mut controls = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(32.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .child(input),
            )
            .child(btn("proxyTest", Btn::Plain, Size::Sm, None, L!("Проверить")).on_click(cx.listener(|this, _, _, cx| this.test_proxy(cx))))
            .child(btn("proxySave", Btn::Primary, Size::Sm, None, L!("Сохранить")).on_click(cx.listener(|this, _, _, cx| this.save_proxy(cx))));
        if has_value {
            controls = controls.child(btn("proxyClear", Btn::Plain, Size::Sm, None, L!("Очистить")).on_click(cx.listener(|this, _, _, cx| {
                if let Some(i) = &this.set_ui.proxy_input {
                    i.update(cx, |i, cx| i.set_text("", cx));
                }
                this.save_proxy(cx);
            })));
        }
        row_wide(L!("Прокси загрузок"), L!("Прокси используется только для загрузок приложения. Оставь поле пустым для прямого подключения. Не указывай логин и пароль.")).child(controls)
    }

    fn proxy_text(&self, cx: &Context<Self>) -> String {
        self.set_ui.proxy_input.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default()
    }

    fn open_cache_folder(&mut self, cx: &mut Context<Self>) {
        self.call("misc:openCacheFolder", vec![], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {}
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn clear_cache(&mut self, cx: &mut Context<Self>) {
        self.call("misc:clearCache", vec![], cx, |this, r, cx| match r {
            Ok(_) => {
                this.toast(L!("Кэш очищен"), ToastKind::Ok, cx);
                this.reload_cache(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn remove_cached(&mut self, key: String, cx: &mut Context<Self>) {
        self.call("misc:cacheRemove", vec![json!(key)], cx, |this, r, cx| match r {
            Ok(v) => {
                if v["ok"].as_bool() != Some(true) {
                    this.toast(L!("Архив уже удалён"), ToastKind::Error, cx);
                }
                this.reload_cache(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn reload_cache(&mut self, cx: &mut Context<Self>) {
        self.call("misc:cacheSize", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.cache_bytes = v.as_f64().unwrap_or(0.);
            }
        });
        self.call("misc:cacheList", vec![], cx, |this, r, _| {
            if let Ok(Value::Array(list)) = r {
                this.set_ui.cache_files = list
                    .iter()
                    .map(|f| super::settings::CacheFile {
                        key: f["key"].as_str().unwrap_or("").to_string(),
                        name: f["name"].as_str().unwrap_or("").to_string(),
                        cat_id: f["categoryId"].as_str().unwrap_or("").to_string(),
                        bytes: f["bytes"].as_f64().unwrap_or(0.),
                    })
                    .collect();
            }
        });
    }

    /// views/settings.ts proxySave: settings:set downloadProxy, trimmed.
    fn save_proxy(&mut self, cx: &mut Context<Self>) {
        let value = self.proxy_text(cx);
        self.call("settings:set", vec![json!("downloadProxy"), json!(value.clone())], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {
                this.set_ui.proxy_value = value.clone();
                this.toast(if value.is_empty() { L!("Прокси отключён") } else { L!("Прокси сохранён") }, ToastKind::Ok, cx);
                this.load_settings(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn test_proxy(&mut self, cx: &mut Context<Self>) {
        let value = self.proxy_text(cx);
        self.call("settings:testProxy", vec![json!(value.clone())], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => this.toast(if value.is_empty() { L!("Прямое подключение включено") } else { L!("Прокси работает") }, ToastKind::Ok, cx),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn set_beta(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_ui.beta.on = on;
        self.call("beta:set", vec![json!(on)], cx, move |this, r, cx| match r {
            Ok(v) => {
                this.set_ui.beta = super::settings::Beta { eligible: v["eligible"].as_bool().unwrap_or(false), on: v["on"].as_bool().unwrap_or(false) };
                this.toast(if this.set_ui.beta.on { L!("Бета-версии включены") } else { L!("Бета-версии выключены") }, ToastKind::Ok, cx);
            }
            Err(e) => {
                this.set_ui.beta.on = !on;
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }

    /// misc:openExternal: the browser gets an http/https address (views/settings.ts open).
    pub fn open_external(&mut self, url: &str, cx: &mut Context<Self>) {
        let url = url.to_string();
        self.call("misc:openExternal", vec![json!(url)], cx, |this, r, cx| {
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }
}
