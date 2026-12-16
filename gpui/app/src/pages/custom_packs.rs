//! The user's own packs (renderer/views/catalog/lists.ts customPacks, mod-window.ts savePack and
//! deletePack, catalog/mods.ts customPacks, catalog/modal/PackList.tsx save row): a catalog pack
//! trimmed to what the person keeps and saved under a name of their own. The original keeps them in
//! localStorage; the port has no such store, so they are a file in the user data folder, and they
//! join the "packs" category beside the catalog's own, marked `custom`.

use gpui::{div, prelude::*, px, AnyElement, Context, Window};
use serde_json::{json, Value};

use super::mod_window_info::pack_names;
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::data::{CatalogData, ModCard};
use crate::dialog::Dialog;
use crate::{Shell, L};

#[derive(Clone, Debug, PartialEq)]
pub struct CustomPack {
    pub name: String,
    pub mods: Vec<String>,
}

fn file() -> std::path::PathBuf {
    crate::data::real_user_data().join("custom-packs.json")
}

pub fn load() -> Vec<CustomPack> {
    let v: Value = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    parse(&v)
}

pub fn parse(v: &Value) -> Vec<CustomPack> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let name = p["name"].as_str()?.to_string();
            let mods = p["mods"].as_array()?.iter().filter_map(|m| m.as_str().map(str::to_string)).collect();
            Some(CustomPack { name, mods })
        })
        .collect()
}

fn save(packs: &[CustomPack]) -> Result<(), String> {
    let v: Vec<Value> = packs.iter().map(|p| json!({ "name": p.name, "mods": p.mods })).collect();
    std::fs::write(file(), Value::Array(v).to_string()).map_err(|e| e.to_string())
}

/// mod-window.ts savePack: a new one under its name, or the one being edited rewritten.
pub fn with_pack(mut packs: Vec<CustomPack>, editing: Option<&str>, name: &str, mods: Vec<String>) -> Vec<CustomPack> {
    packs.retain(|p| p.name != name && Some(p.name.as_str()) != editing);
    packs.push(CustomPack { name: name.to_string(), mods });
    packs
}

/// The packs category with the user's own among its mods (catalog/mods.ts modsOf).
pub fn apply(catalog: &mut CatalogData, packs: &[CustomPack]) {
    let Some(cat) = catalog.categories.iter_mut().find(|c| c.id == "packs") else { return };
    cat.mods.retain(|m| !m.custom);
    for p in packs {
        cat.mods.push(ModCard {
            group_id: None,
            group: None,
            name: p.name.clone().into(),
            cat_id: cat.id.clone(),
            cat_label: cat.label.clone(),
            file: None,
            preview_name: None,
            styles: vec![],
            author: "".into(),
            authors: vec![],
            tags: vec![],
            preview: None,
            date: 0.,
            custom: true,
        });
    }
}

/// The window's raw record of one of them, as the catalog's own packs have it.
pub fn raw_of(packs: &[CustomPack], name: &str) -> Option<Value> {
    packs.iter().find(|p| p.name == name).map(|p| json!({ "name": p.name, "type": "pack", "mods": p.mods, "_custom": true }))
}

impl Shell {
    /// The row under a pack's members: save what is kept as a pack of one's own, or delete it.
    pub fn pack_save_row(&mut self, custom: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .gap_2()
            .child(btn("packSave", Btn::Plain, Size::Sm, Some("bookmark_add"), L!("Сохранить пак")).on_click(cx.listener(|this, _, window, cx| this.pack_save_ask(window, cx))))
            .when(custom, |d| {
                d.child(btn("packDelete", Btn::Plain, Size::Sm, None, L!("Удалить пак")).on_click(cx.listener(|this, _, window, cx| this.pack_delete_ask(window, cx))))
            })
            .mt(px(2.))
            .into_any_element()
    }

    fn pack_save_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        let editing = m.card.custom.then(|| m.card.name.to_string());
        let Some(raw) = self.mod_info.raw.clone() else { return };
        let kept: Vec<String> = pack_names(&raw).into_iter().filter(|n| !self.mod_info.pack_excluded.contains(n)).collect();
        if kept.is_empty() {
            return self.toast(L!("В паке не осталось модов"), ToastKind::Info, cx);
        }
        let input = self.prompt_input.clone();
        input.update(cx, |i, cx| i.set_text(editing.as_deref().unwrap_or(""), cx));
        let d = Dialog::prompt(L!("Название своего пака…"), input, L!("Сохранить пак"), move |this, name, cx| {
            if name.is_empty() {
                return this.toast(L!("Введи название пака"), ToastKind::Info, cx);
            }
            let packs = with_pack(this.custom_packs.clone(), editing.as_deref(), &name, kept.clone());
            let close = editing.is_some() || this.category.as_deref() == Some("packs");
            let write = packs.clone();
            cx.spawn(async move |this, cx| {
                let res = cx.background_executor().spawn(async move { save(&write) }).await;
                let _ = this.update(cx, |this, cx| match res {
                    Ok(()) => {
                        this.custom_packs = packs;
                        apply(&mut this.catalog, &this.custom_packs);
                        this.search_results = crate::data::search(&this.catalog, &this.query);
                        this.toast(L!("Пак «{0}» сохранён — он появился в категории Паки", name), ToastKind::Ok, cx);
                        if close {
                            this.close_mod(cx);
                        }
                        cx.notify();
                    }
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                });
            })
            .detach();
        });
        self.open_dialog(d, window, cx);
    }

    fn pack_delete_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.modal.as_ref().filter(|m| m.card.custom).map(|m| m.card.name.to_string()) else { return };
        let d = Dialog::confirm(L!("Удалить пак «{0}»?", name.clone()), L!("Удалить пак"), true, move |this, cx| {
            let packs: Vec<CustomPack> = this.custom_packs.iter().filter(|p| p.name != name).cloned().collect();
            let write = packs.clone();
            cx.spawn(async move |this, cx| {
                let res = cx.background_executor().spawn(async move { save(&write) }).await;
                let _ = this.update(cx, |this, cx| match res {
                    Ok(()) => {
                        this.custom_packs = packs;
                        apply(&mut this.catalog, &this.custom_packs);
                        this.search_results = crate::data::search(&this.catalog, &this.query);
                        this.close_mod(cx);
                        cx.notify();
                    }
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                });
            })
            .detach();
        });
        self.open_dialog(d, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_kept_under_its_name_and_renamed_in_place() {
        let a = vec![CustomPack { name: "A".into(), mods: vec!["x".into()] }];
        let b = with_pack(a.clone(), None, "B", vec!["y".into()]);
        assert_eq!(b.len(), 2);
        let c = with_pack(b, Some("A"), "C", vec!["z".into()]);
        assert_eq!(c.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["B", "C"]);
        let d = with_pack(c, None, "B", vec![]);
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn the_file_reads_back() {
        let v = json!([{ "name": "A", "mods": ["x", 1] }, { "mods": [] }]);
        assert_eq!(parse(&v), vec![CustomPack { name: "A".into(), mods: vec!["x".into()] }]);
    }
}
