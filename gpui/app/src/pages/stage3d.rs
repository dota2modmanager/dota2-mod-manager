//! Who else stands on the 3D stage of hero3d.rs: a catalog mod in its window (catalog/modal
//! stage.ts, ModStage.tsx, PropStage.tsx) and an effect in its editor (catalog/fx/EffectStage.tsx).
//! A mod is downloaded and unpacked off the stage's thread, so a hero can be drawn meanwhile.

use gpui::{div, prelude::*, px, AnyElement, Context, Window};
use serde_json::{json, Value};

use mm_core::MODEL_CATEGORIES;

use super::hero3d::{Look, Subject};
use super::pref3d::{Open, Place};
use crate::data::ModCard;
use crate::theme::*;
use crate::{Shell, L};

/// The categories whose mods are a hero or a hero's item.
const STAGED: [&str; 2] = ["heroes", "hero-items"];

/// What is known of the mod in the window: the archive it was asked about, and the answer.
#[derive(Default)]
pub struct ModStage {
    key: (String, String),
    answer: Answer,
    /// Which of a world mod's models is on the stage.
    index: usize,
}

#[derive(Default)]
enum Answer {
    #[default]
    Waiting,
    /// It is unpacked; the hero it is for, when it is a hero's.
    Ready(Option<String>),
    Failed(String),
}

/// The mod's archive and the name that says its hero when its files do not, or None for a mod that
/// is no model's, that installs from a link, or that is a pack.
fn stage_of(card: &ModCard, file: Option<&str>, pack: bool) -> Option<(String, String)> {
    let staged = STAGED.contains(&card.cat_id.as_str()) || MODEL_CATEGORIES.contains(&card.cat_id.as_str());
    let file = file.filter(|f| {
        let f = f.to_lowercase();
        f.ends_with(".zip") || f.ends_with(".vpk")
    })?;
    // a hero item sits in its hero's group ("Alchemist"), which names the hero better than it does
    let hint = card.group.clone().filter(|_| STAGED.contains(&card.cat_id.as_str()));
    (staged && !pack && !card.custom).then(|| (file.to_string(), hint.unwrap_or_else(|| card.name.to_string())))
}

impl Shell {
    /// The mod of the window on the stage, in place of its picture; None when it has no 3D.
    pub(super) fn mod3d_stage(
        &mut self,
        card: &ModCard,
        (file, pack): (Option<&str>, bool),
        picture: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<AnyElement, AnyElement> {
        let off = self.settings.preview3d.open(Place::Catalog) == Open::Off;
        let Some((file, hint)) = stage_of(card, file, pack).filter(|_| !off) else { return Err(picture) };
        let key = format!("{}|{file}", card.cat_id);
        Ok(self.gate3d(Place::Catalog, &key, picture, window, cx, |this, picture, window, cx| {
            this.mod3d_open(card, (file, hint), picture, window, cx)
        }))
    }

    /// The mod on the stage, once its window is to show it in 3D.
    fn mod3d_open(&mut self, card: &ModCard, (file, hint): (String, String), picture: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let category = card.cat_id.clone();
        let key = (category.clone(), file.clone());
        if self.mod3d.key != key {
            self.mod3d = ModStage { key: key.clone(), ..ModStage::default() };
            let args = vec![json!(category), json!(file), json!(hint)];
            self.call("preview3d:modHero", args, cx, move |this, r, _| {
                if this.mod3d.key == key {
                    this.mod3d.answer = match r {
                        Ok(v) => Answer::Ready(v["hero"].as_str().map(String::from)),
                        Err(e) => Answer::Failed(e),
                    };
                }
            });
        }
        let prop = MODEL_CATEGORIES.contains(&category.as_str());
        let look = |note| Look { note, cover: true };
        match &self.mod3d.answer {
            Answer::Waiting => Shell::stage_waits(picture, L!("Скачиваю мод…")),
            Answer::Failed(e) => Shell::stage_waits(picture, e.clone()),
            Answer::Ready(_) if prop => {
                let subject = Subject::Prop { category, file, index: self.mod3d.index };
                self.stage3d(subject, picture, look(L!("Скачиваю мод и собираю модели…")), window, cx)
            }
            Answer::Ready(Some(hero)) => {
                let subject = Subject::Mod { category, file, hero: hero.clone() };
                self.stage3d(subject, picture, look(L!("Собираю героя с файлами мода…")), window, cx)
            }
            Answer::Ready(None) => Shell::stage_waits(picture, L!("Не понял, для какого героя этот мод")),
        }
    }

    /// Another of a world mod's models is picked.
    pub(super) fn mod3d_pick(&mut self, index: usize) {
        self.mod3d.index = index;
    }

    /// The picture with a word over its foot.
    pub(super) fn stage_waits(picture: AnyElement, note: String) -> AnyElement {
        let note = div()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(shadow_ink(0.7))
            .text_size(px(TEXT_SM))
            .text_color(white())
            .child(note);
        div()
            .size_full()
            .relative()
            .child(div().absolute().inset_0().child(picture))
            .child(div().absolute().left_3().right_3().bottom_3().flex().justify_center().child(note))
            .into_any_element()
    }

    /// An effect with the editor's changes in it, alone on black; `play` goes up to play it again.
    pub(super) fn effect3d_stage(
        &mut self,
        (path, edits, play): (String, Value, u32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = Look { note: L!("Загружаю…"), cover: false };
        self.stage3d(Subject::Effect { path, edits, play }, div().into_any_element(), look, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(cat: &str, group: Option<&str>) -> ModCard {
        ModCard {
            group_id: None,
            group: group.map(String::from),
            name: "Golden Axe".into(),
            cat_id: cat.into(),
            cat_label: "".into(),
            file: None,
            preview_name: None,
            styles: vec![],
            author: "".into(),
            authors: vec![],
            tags: vec![],
            preview: None,
            date: 0.,
            custom: false,
        }
    }

    #[test]
    fn a_hero_mod_is_named_by_its_group_and_a_ward_by_itself() {
        let of = |cat, group, file| stage_of(&card(cat, group), Some(file), false).map(|s| s.1);
        assert_eq!(of("hero-items", Some("Alchemist"), "a.zip").as_deref(), Some("Alchemist"));
        assert_eq!(of("wards", Some("Golden"), "a.VPK").as_deref(), Some("Golden Axe"));
        assert_eq!(of("huds", None, "a.zip"), None);
        assert_eq!(of("heroes", None, "https://x/y"), None);
        assert_eq!(stage_of(&card("heroes", None), Some("a.zip"), true), None);
    }
}
