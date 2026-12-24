//! The question before mods are deleted: what goes, by its picture, and whether it can be had again.
//! Nothing deleted goes to a bin, so a file the player brought themselves is gone for good; a mod
//! that is on can be switched off from here instead.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight};
use serde_json::json;

use super::lib_thumbs::Want;
use super::widgets::{foot, framed};
use crate::chrome::ToastKind;
use crate::dialog::{Body, Dialog};
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

/// Up to this many mods are listed by name; more are counted by what becomes of them.
const ROWS: usize = 5;
/// The pictures in the strip over a count.
const STRIP: usize = 6;
/// The names given of the mods that cannot be had again.
const NAMED: usize = 3;

/// Whether what is deleted can be had again, and where.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Again {
    Catalog,
    /// a look worn in the builder
    Look,
    Reward,
    /// the builder's own file: the looks stay picked, and the next change builds it again
    Looks,
    /// the app built it here
    Made,
    /// the catalog had it and has it no more
    Delisted,
    /// the player's own file
    Never,
    /// the catalog is not here to tell
    Unknown,
}

impl Again {
    fn lost(self) -> bool {
        matches!(self, Again::Delisted | Again::Never)
    }

    fn words(self) -> String {
        match self {
            Again::Catalog => L!("Его можно снова поставить из каталога."),
            Again::Look => L!("Его можно снова надеть в «Предметах»."),
            Again::Reward => L!("Это награда ивента. Скачать её снова можно, пока ивент идёт."),
            Again::Looks => L!("Образы из «Предметов» пропадут из игры. Вернутся, когда поменяешь там что-нибудь."),
            Again::Made => L!("Это собрано в приложении. Чтобы вернуть, придётся собирать заново."),
            Again::Delisted => L!("Этого мода больше нет в каталоге. Вернуть его не получится."),
            Again::Never => L!("Это твой файл, в каталоге его нет. Без своей копии вернуть его не получится."),
            Again::Unknown => String::new(),
        }
    }
}

/// How many mods are lost, can be had again, and have to be built again.
fn counts(all: &[Again]) -> (usize, usize, usize) {
    let lost = all.iter().filter(|a| a.lost()).count();
    let made = all.iter().filter(|a| **a == Again::Made).count();
    (lost, all.len() - lost - made, made)
}

/// The line under several mods; the rows of those that cannot be had again are marked.
fn many_words(all: &[Again]) -> String {
    let lost = all.iter().filter(|a| a.lost()).count();
    if lost == 0 {
        String::new()
    } else if lost == all.len() {
        L!("Их нет в каталоге. Без своих копий вернуть их не получится.")
    } else {
        L!("Отмеченных нет в каталоге. Без своих копий вернуть их не получится.")
    }
}

pub struct Gone {
    /// the record's id, a pack's member's key (`pack/member`) or `ext:` and a file's key
    key: String,
    name: String,
    again: Again,
}

pub struct Removal {
    pub title: String,
    /// what kind of mod it is, over the name
    sub: String,
    items: Vec<Gone>,
    why: String,
    lost: bool,
}

impl Shell {
    fn again(&self, key: &str) -> Again {
        if let Some(r) = self.installed.iter().find(|r| r.id == key) {
            // a pack comes back as far as what is in it does
            if r.pack && !r.members.is_empty() {
                let inside = r.members.iter().map(|m| self.again(&format!("{}/{}", r.id, m.id)));
                return inside.reduce(|a, b| if a.lost() { a } else { b }).unwrap_or(Again::Unknown);
            }
            if r.cosmetic {
                return Again::Look;
            }
            if r.source.as_deref().is_some_and(|s| s.starts_with("event:")) {
                return Again::Reward;
            }
            if r.looks_pak {
                return Again::Looks;
            }
            if r.made {
                return Again::Made;
            }
            return self.listed(&r.category_id, &r.catalog_name, key);
        }
        let member = key.split_once('/').and_then(|(p, x)| self.installed.iter().find(|r| r.id == p)?.members.iter().find(|m| m.id == x));
        member.map_or(Again::Never, |m| self.listed(&m.category_id, &m.name, key))
    }

    fn listed(&self, category: &str, name: &str, key: &str) -> Again {
        if self.catalog.total == 0 {
            return Again::Unknown;
        }
        let src = self.lib.thumb_src.get(key);
        let matched = src.is_some_and(|s| s.matched.is_some());
        let Some(cat) = self.catalog.category(category) else { return if matched { Again::Catalog } else { Again::Never } };
        let low = name.to_lowercase();
        let file = src.and_then(|s| s.file_ref.as_deref());
        let has = |m: &crate::data::ModCard| {
            m.name.to_lowercase() == low || file.is_some_and(|f| m.file.as_deref() == Some(f) || m.styles.iter().any(|s| s.file.as_deref() == Some(f)))
        };
        if matched || cat.mods.iter().any(has) {
            Again::Catalog
        } else if file.is_some() {
            Again::Delisted
        } else {
            Again::Never
        }
    }

    /// The question about these records, members and files; a pack alone shows what is in it.
    pub fn removal(&self, title: String, keys: &[String]) -> Removal {
        let gone = |key: &str, name: &str| Gone { key: key.to_string(), name: name.to_string(), again: self.again(key) };
        let of = |key: &str| {
            if let Some(r) = self.installed.iter().find(|r| r.id == key) {
                return Some(gone(key, &r.name));
            }
            if let Some(f) = key.strip_prefix("ext:") {
                return self.external.iter().find(|e| e.key == f).map(|e| gone(key, &e.name));
            }
            let (p, x) = key.split_once('/')?;
            let m = self.installed.iter().find(|r| r.id == p)?.members.iter().find(|m| m.id == x)?;
            Some(gone(key, &m.name))
        };
        let one = (keys.len() == 1).then(|| keys[0].as_str());
        let rec = one.and_then(|k| self.installed.iter().find(|r| r.id == k));
        if let Some(pack) = rec.filter(|r| r.pack && !r.members.is_empty()) {
            let inside: Vec<String> = pack.members.iter().map(|m| format!("{}/{}", pack.id, m.id)).collect();
            let all: Vec<Again> = inside.iter().map(|k| self.again(k)).collect();
            return Removal {
                title,
                sub: L!("Удалится всё, что внутри: {0}", inside.len()),
                items: inside.iter().filter_map(|k| of(k)).collect(),
                why: many_words(&all),
                lost: all.iter().any(|a| a.lost()),
            };
        }
        let all: Vec<Again> = keys.iter().map(|k| self.again(k)).collect();
        let why = match one {
            Some(k) if k.starts_with("ext:") => L!("Приложение этот файл не ставило. Без своей копии вернуть его не получится."),
            Some(_) => all[0].words(),
            None => many_words(&all),
        };
        Removal {
            title,
            sub: rec.map(|r| r.sub.to_string()).unwrap_or_default(),
            items: keys.iter().filter_map(|k| of(k)).collect(),
            why,
            lost: all.iter().any(|a| a.lost()),
        }
    }

    /// The dialog about them, with "just switch off" when one of them is on and can be.
    pub fn removal_dialog(&self, title: String, keys: &[String], ok: String, then: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Dialog {
        let mut d = Dialog::confirm(String::new(), ok, true, then);
        d.body = Body::Remove(self.removal(title, keys));
        let on: Vec<String> = keys.iter().filter(|k| self.installed.iter().any(|r| &r.id == *k && r.enabled && !r.font)).cloned().collect();
        // a member is switched in its pack, a stray file in its row
        if self.master_off || on.is_empty() || keys.iter().any(|k| !self.installed.iter().any(|r| &r.id == k)) {
            return d;
        }
        d.with_extra(L!("Просто выключить"), "toggle_off", move |this, cx| {
            this.lib.sel.clear();
            this.call("mods:setEnabledMany", vec![json!(on), json!(false)], cx, |this, r, cx| {
                match &r {
                    Ok(v) if v["error"].is_null() && v["errors"].as_array().is_none_or(|e| e.is_empty()) => this.toast(L!("Выключено. Включить можно в «Моих модах»"), ToastKind::Ok, cx),
                    _ => {}
                }
                this.reloaded(r, cx);
            });
        })
    }

    /// Mods of the kinds this copy lacks, `n` from the catalog, to look at the question with: on the
    /// screen only, gone with the next `mods:list`.
    #[cfg(feature = "ui-live")]
    pub fn pose_removals(&mut self, n: usize) {
        let card = |c: &crate::data::ModCard| json!({ "id": format!("pose-{}-{}", c.cat_id, c.name), "name": c.name.to_string(), "categoryId": c.cat_id, "fileRef": c.file });
        const KINDS: [&str; 10] = ["heroes", "terrains", "mega-kill", "huds", "couriers", "wards", "music", "cursors", "announcers", "backgrounds"];
        let from: Vec<_> = (0..n).filter_map(|i| self.catalog.category(KINDS[i % KINDS.len()])?.mods.get(i / KINDS.len()).map(card)).collect();
        let own = |id: &str, name: &str, heroes: &[&str]| json!({ "id": format!("pose-own{id}"), "name": name, "categoryId": "imported", "heroNames": heroes });
        let mut owns = vec![own("", "Мой кастомный Инвокер", &["Invoker"])];
        let mut packs = vec![];
        if n > KINDS.len() {
            owns.push(own("2", "pudge_arcana_final_v3_FIXED_by_vasya_really_long_file_name_from_discord_dir", &["Pudge"]));
            owns.push(own("3", "Набор на трёх героев", &["Axe", "Lina", "Luna"]));
            owns.push(own("4", "pak17_dir", &[]));
            owns.push(own("5", "Скин на Рубика", &["Rubick"]));
            packs.push(json!({ "id": "pose-packcat", "name": "Всё из каталога", "kind": "pack", "categoryId": "pack", "members": from[..12.min(from.len())] }));
        }
        let inside: Vec<_> = from.iter().chain(&owns).cloned().collect();
        packs.push(json!({ "id": "pose-pack", "name": "Турбо", "kind": "pack", "categoryId": "pack", "members": inside }));
        if n <= KINDS.len() {
            owns.push(json!({ "id": "pose-gone", "name": "Anime Lina", "categoryId": "heroes", "fileRef": "files/no-such-file.zip" }));
            owns.push(json!({ "id": "pose-reward", "name": "Морозный олень", "categoryId": "couriers", "source": "event:pose" }));
        }
        let stray = json!([{ "key": "pose-stray", "name": "pak42_dir.vpk", "enabled": true, "heroNames": ["Pudge"] }]);
        let v = json!({ "external": stray, "installed": from.into_iter().chain(owns).chain(packs).collect::<Vec<_>>() });
        self.installed.retain(|r| !r.id.starts_with("pose-"));
        let (mods, files, _) = crate::data::installed_from(&v, &self.catalog);
        self.installed.extend(mods);
        self.external.retain(|f| f.key != "pose-stray");
        self.external.extend(files);
        self.lib.thumb_src.insert("ext:pose-stray".into(), super::lib_thumbs::src_of(&v["external"][0]));
        for m in v["installed"].as_array().into_iter().flatten() {
            let id = m["id"].as_str().unwrap_or("");
            self.lib.thumb_src.insert(id.to_string(), super::lib_thumbs::src_of(m));
            for x in m["members"].as_array().into_iter().flatten() {
                self.lib.thumb_src.insert(format!("{id}/{}", x["id"].as_str().unwrap_or("")), super::lib_thumbs::src_of(x));
            }
        }
        self.lib.thumb_cache.clear();
    }

    fn gone_picture(&mut self, key: &str, w: f32, h: f32, cx: &mut Context<Self>) -> Div {
        if let Some(i) = self.installed.iter().position(|r| r.id == key) {
            return self.lib_thumb_in(i, w, h, cx);
        }
        let want = if key.starts_with("ext:") { Want::Ext } else { Want::Rec };
        let pic = self.thumb_pic(key, want);
        let art = self.pic_view(&pic, Some("extension"), RADIUS_XS, cx);
        div().w(px(w)).h(px(h)).flex_none().rounded(px(RADIUS_XS)).overflow_hidden().bg(bg_elev()).flex().items_center().justify_center().child(art)
    }

    /// Too many to list: a strip of them, and how many come back and how many do not, those by name.
    fn many_box(&mut self, r: &Removal, head: Div, actions: Div, cx: &mut Context<Self>) -> AnyElement {
        let all: Vec<Again> = r.items.iter().map(|g| g.again).collect();
        let (lost, back, made) = counts(&all);
        // the place of the count holds a picture when only one more is left
        let shown = if r.items.len() <= STRIP + 1 { r.items.len() } else { STRIP };
        let mut strip = div().flex().gap(px(8.));
        // one of a kind each before a second of any, so that the strip looks like the choice
        let mut seen = std::collections::HashSet::new();
        let (first, rest): (Vec<_>, Vec<_>) = r.items.iter().partition(|g| seen.insert(self.kind_of_gone(&g.key)));
        for g in first.into_iter().chain(rest).take(shown) {
            strip = strip.child(self.gone_picture(&g.key, 60., 40., cx));
        }
        let more = div().flex_1().h(px(40.)).rounded(px(RADIUS_XS)).bg(surface_hover()).flex().items_center().justify_center();
        let left = r.items.len() - shown;
        let strip = strip.when(left > 0, |d| d.child(more.text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(muted()).child(format!("+{left}"))));
        let row = |ic: &str, colour: gpui::Rgba, words: String, n: usize| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(14.))
                .child(icon(ic, 18.).text_color(colour))
                .child(div().flex_1().min_w_0().child(words))
                .child(div().font_weight(FontWeight::BOLD).child(n.to_string()))
        };
        let mut rows = div().flex().flex_col().gap(px(10.));
        if back > 0 {
            rows = rows.child(row("restart_alt", muted(), L!("Можно поставить или надеть снова"), back).text_color(muted()));
        }
        if made > 0 {
            rows = rows.child(row("build", muted(), L!("Придётся собирать заново"), made).text_color(muted()));
        }
        let gone = (lost > 0).then(|| {
            let mut names = div().flex().flex_col().gap(px(4.)).pl(px(28.)).text_size(px(TEXT_SM)).text_color(muted());
            for g in r.items.iter().filter(|g| g.again.lost()).take(if lost == NAMED + 1 { lost } else { NAMED }) {
                names = names.child(div().min_w_0().truncate().child(g.name.clone()));
            }
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(14.))
                .rounded(px(RADIUS_SM))
                .border_1()
                .border_color(alpha(warning(), 0.35))
                .bg(alpha(warning(), 0.08))
                .child(row("warning", warning(), L!("Без своих копий не вернуть"), lost).font_weight(FontWeight::SEMIBOLD))
                .child(names.when(lost > NAMED + 1, |d| d.child(L!("и ещё {0}", lost - NAMED))))
        });
        let body = div().p(px(24.)).flex().flex_col().gap(px(18.)).child(head).child(strip).children(gone).child(rows);
        framed("dialogBox", 520., vec![body.into_any_element(), foot(vec![actions.into_any_element()]).into_any_element()]).into_any_element()
    }

    fn kind_of_gone(&self, key: &str) -> String {
        if let Some(r) = self.installed.iter().find(|r| r.id == key) {
            return r.category_id.clone();
        }
        self.lib.thumb_src.get(key).map(|s| s.category_id.clone()).unwrap_or_default()
    }

    pub fn removal_box(&mut self, r: &Removal, actions: Div, cx: &mut Context<Self>) -> AnyElement {
        let title = div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).line_height(gpui::relative(1.3)).child(r.title.clone());
        let sub = (!r.sub.is_empty()).then(|| div().text_size(px(TEXT_SM)).text_color(muted()).child(r.sub.clone()));
        let why = (!r.why.is_empty()).then(|| {
            let (ic, colour) = if r.lost { ("warning", warning()) } else { ("restart_alt", muted()) };
            div()
                .flex()
                .items_start()
                .gap(px(10.))
                .text_size(px(14.))
                .line_height(gpui::relative(1.45))
                .child(div().flex_none().mt(px(1.)).child(icon(ic, 18.).text_color(colour)))
                .child(div().flex_1().min_w_0().text_color(if r.lost { text() } else { muted() }).child(r.why.clone()))
        });
        let head = div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(title).children(sub);
        let body = div().p(px(24.)).flex().flex_col().gap(px(18.));
        let body = if let [one] = r.items.as_slice() {
            let art = self.gone_picture(&one.key, 136., 84., cx);
            body.child(div().flex().items_center().gap(px(18.)).child(art).child(head))
        } else if r.items.len() > ROWS {
            return self.many_box(r, head, actions, cx);
        } else {
            let mut list = div().flex().flex_col().gap(px(8.));
            for g in &r.items {
                let art = self.gone_picture(&g.key, 60., 37., cx);
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(art)
                        .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(g.name.clone()))
                        .when(g.again.lost(), |d| d.child(icon("warning", 17.).text_color(warning()))),
                );
            }
            body.child(head).child(list)
        };
        framed("dialogBox", 520., vec![body.children(why).into_any_element(), foot(vec![actions.into_any_element()]).into_any_element()]).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mod_is_counted_once() {
        let all = [Again::Catalog, Again::Look, Again::Looks, Again::Reward, Again::Unknown, Again::Made, Again::Never, Again::Delisted];
        assert_eq!(counts(&all), (2, 5, 1));
    }

    #[test]
    fn several_mods_are_warned_of_only_when_some_cannot_come_back() {
        assert!(many_words(&[Again::Catalog, Again::Look, Again::Unknown]).is_empty());
        let (some, all) = (many_words(&[Again::Catalog, Again::Never, Again::Delisted]), many_words(&[Again::Never, Again::Never]));
        assert!(!some.is_empty() && !all.is_empty() && some != all);
    }
}
