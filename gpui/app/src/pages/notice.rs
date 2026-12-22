//! What stands over the catalog and My mods until it is put away or no longer true: the notice the
//! signed config brought (renderer/ui/notice.ts), the catalog maintainer's note on a category
//! (catalog/category-note.ts) and that there is no Dota to install into (views/catalog.ts
//! showNoGameBanner).

use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};
use serde_json::{json, Value};

use super::lib_banners::Kind;
use super::widgets::{btn, Btn, Size};
use crate::{Shell, L};

/// `config:state`'s notices and the ids put away.
#[derive(Default)]
pub struct News {
    list: Vec<Value>,
    seen: Vec<String>,
}

fn ids(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect()
}

impl News {
    /// The newest one not put away: the config lists them newest first.
    fn live(&self) -> Option<&Value> {
        self.list.iter().find(|n| n["id"].as_str().is_some_and(|id| !self.seen.iter().any(|s| s == id)))
    }
}

/// Where a link in a category's note goes: a category of the catalog's site is that category here.
fn category_of(url: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, v)| *n == k && !v.is_empty()).map(|(_, v)| v);
    get("category").filter(|_| get("mod").is_none()).map(str::to_string)
}

impl Shell {
    pub fn ask_news(&mut self, cx: &mut Context<Self>) {
        self.call("config:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.news_said(&v);
            }
        });
    }

    /// An answer of `config:state`, whoever asked.
    pub fn news_said(&mut self, v: &Value) {
        self.news = News { list: v["notices"].as_array().cloned().unwrap_or_default(), seen: ids(&v["seen"]) };
        // My mods measures its banners once per revision
        self.lib.banners.rev = self.lib.banners.rev.wrapping_add(1);
    }

    fn news_put_away(&mut self, id: String, cx: &mut Context<Self>) {
        self.news.seen.push(id.clone());
        self.lib.banners.rev = self.lib.banners.rev.wrapping_add(1);
        self.call("config:noticeSeen", vec![json!(id)], cx, |_, _, _| {});
        cx.notify();
    }

    pub(super) fn news_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let n = self.news.live()?;
        let warn = n["level"] == "warn";
        let id = n["id"].as_str().unwrap_or("").to_string();
        // one text, so a long notice wraps by words and not by pieces
        let text = div().min_w_0().child(n["text"].as_str().unwrap_or("").to_string()).into_any_element();
        let more = n["url"].as_str().filter(|u| !u.is_empty()).map(str::to_string).map(|url| {
            btn("noticeMore", Btn::Ghost, Size::Sm, None, L!("Подробнее")).on_click(cx.listener(move |this, _, _, cx| this.open_external(&url, cx)))
        });
        let seen = btn("noticeSeen", Btn::Ghost, Size::Sm, None, L!("Понятно"))
            .on_click(cx.listener(move |this, _, _, cx| this.news_put_away(id.clone(), cx)));
        let buttons = div().flex().flex_none().gap_1().children(more).child(seen).into_any_element();
        Some(self.banner_box(if warn { Kind::Warn } else { Kind::Info }, if warn { "warning" } else { "campaign" }, vec![text], Some(buttons)))
    }

    /// The most pressing first: with no game, nothing else on the screen matters yet.
    pub(super) fn catalog_banners(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        // `settings:get` has not answered yet: not the same as no game
        if !self.settings.dota_path_valid && self.lib.banners.settings.is_object() {
            let find = btn("findDotaBtn", Btn::Plain, Size::Sm, Some("search"), L!("Искать снова")).on_click(cx.listener(|this, _, _, cx| this.detect_dota(cx)));
            let pick = btn("pickDotaBtn", Btn::Primary, Size::Sm, Some("folder_open"), L!("Указать папку")).on_click(cx.listener(|this, _, _, cx| this.browse_dota(cx)));
            out.push(self.banner_box(
                Kind::Warn,
                "warning",
                vec![Self::bold(L!("Dota 2 не найдена")), Self::plain(L!(" — моды ставить некуда. Проверь, что игра установлена, или укажи её папку вручную."))],
                Some(div().flex().flex_none().gap_2().child(find).child(pick).into_any_element()),
            ));
        }
        out.extend(self.news_banner(cx));
        // only on the category's own screen, not over a search or the newest mods
        let cat = self.category.as_deref().filter(|_| self.query.is_empty() && !self.cat.all_recent);
        if let Some(note) = cat.and_then(|c| self.catalog.notes.get(c)) {
            let id = SharedString::from(format!("note-{}", cat.unwrap_or("")));
            let words = self.guide_rich_text(id, note, cx, |this, url, cx| match category_of(url).filter(|c| this.catalog.category(c).is_some()) {
                Some(cat) => this.open_category(Some(cat), cx),
                None => this.open_external(url, cx),
            });
            out.push(self.banner_box(Kind::Quiet, "info", vec![div().min_w_0().child(words).into_any_element()], None));
        }
        out
    }

    /// The catalog's screen under its banners, which take no room when there are none.
    pub(super) fn under_banners(&self, screen: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let banners = self.catalog_banners(cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .when(!banners.is_empty(), |d| d.child(div().flex_none().pt(px(22.)).px(px(26.)).children(banners)))
            .child(div().flex_1().min_h_0().flex().child(screen))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_put_away_makes_room_for_the_next() {
        let mut n = News { list: vec![json!({ "id": "b", "text": "new" }), json!({ "id": "a", "text": "old" })], seen: vec![] };
        assert_eq!(n.live().unwrap()["id"], "b");
        n.seen.push("b".into());
        assert_eq!(n.live().unwrap()["id"], "a");
        n.seen.push("a".into());
        assert!(n.live().is_none());
    }

    #[test]
    fn a_link_to_a_category_stays_in_the_app_and_one_to_a_mod_does_not() {
        assert_eq!(category_of("https://site.dev/?category=huds").as_deref(), Some("huds"));
        assert_eq!(category_of("https://site.dev/?category=huds&mod=X"), None);
        assert_eq!(category_of("https://site.dev/guide"), None);
    }
}
