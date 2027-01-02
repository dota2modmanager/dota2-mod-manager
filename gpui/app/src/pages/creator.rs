//! The author's desk (renderer/creator/CreatorModal.tsx, Header.tsx, Consent.tsx, views/creator.ts):
//! drafts of mods for the catalog, kept on this computer, and a finished one sent to the catalog.
//! This file holds the screen's whole state (CreatorUi, one field in Shell), the open window with
//! its head and tabs, the list of drafts, the terms, and the sending. The wizard is in
//! creator_draft.rs, the author's mods and the history in creator_lists.rs, the pure rules in
//! creator_model.rs.
//!
//! Sending (views/creator.ts uploadDraft): the core answers only after the catalog made its pull
//! request, 18 s and more, and waits up to 120 s itself. So there is no timeout here: the call
//! runs in the background, the state of it lives in `CreatorUi::sending` (not in the window), and
//! the result comes as a toast whether the desk is open or not. A failed send is never retried.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Image};
use serde_json::{json, Map, Value};

use super::creator_model::*;
use super::person::same_name;
use super::widgets::{btn, fchip, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::text_input::{Changed, TextInput};
use crate::theme::*;
use crate::{Page, Shell, L};

/// views/creator.ts NOT_MODS: the categories the catalog's upload page refuses.
const NOT_MODS: [&str; 7] = ["packs", "cursors", "tools", "news", "guides", "sites", "fonts"];
const VIDEO_CATS: [&str; 4] = ["sounds", "hero-sounds", "huds", "ti-bp-effects"];
const SLOT_EXCLUDE: [&str; 3] = ["effects", "icons", "sounds"];

/// One style of a draft.
#[derive(Clone, Default)]
pub struct DStyle {
    pub label: String,
    pub vpk: bool,
    pub picture: bool,
    pub colors: Vec<String>,
}

/// A draft as creator:list shows it (api/creator.ts CreatorDraft).
#[derive(Clone, Default)]
pub struct Draft {
    pub id: String,
    pub name: String,
    pub category: String,
    pub subcategory: String,
    pub hero: String,
    pub description: String,
    pub author_mode: String,
    pub author: String,
    pub author_url: String,
    pub extra_mode: String,
    pub extra_origin: String,
    pub extra_name: String,
    pub extra_url: String,
    pub video: String,
    pub tags: HashMap<String, bool>,
    pub styles: Vec<DStyle>,
    pub replaces: Option<(String, String)>,
    pub pictures: Vec<Option<Arc<Image>>>,
    pub missing: Vec<String>,
    pub problems: Vec<String>,
}

impl Draft {
    pub fn from_value(v: &Value) -> Draft {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let list = |k: &str| -> Vec<String> { v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect() };
        Draft {
            id: s("id"),
            name: s("name"),
            category: s("category"),
            subcategory: s("subcategory"),
            hero: s("hero"),
            description: s("description"),
            author_mode: s("authorMode"),
            author: s("author"),
            author_url: s("authorUrl"),
            extra_mode: if s("extraMode").is_empty() { "none".into() } else { s("extraMode") },
            extra_origin: if s("extraOrigin").is_empty() { "existing".into() } else { s("extraOrigin") },
            extra_name: s("extraName"),
            extra_url: s("extraUrl"),
            video: s("video"),
            tags: v["tags"].as_object().map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_bool() == Some(true))).collect()).unwrap_or_default(),
            styles: v["styles"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| DStyle {
                    label: x["label"].as_str().unwrap_or("").to_string(),
                    vpk: x["vpk"].as_str().is_some_and(|p| !p.is_empty()),
                    picture: x["picture"].as_str().is_some_and(|p| !p.is_empty()),
                    colors: x["colors"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect(),
                })
                .collect(),
            replaces: v["replaces"]["name"].as_str().map(|n| (v["replaces"]["category"].as_str().unwrap_or("").to_string(), n.to_string())),
            pictures: v["pictures"].as_array().into_iter().flatten().map(|p| p.as_str().and_then(crate::previews::from_data_uri)).collect(),
            missing: list("missing"),
            problems: list("problems"),
        }
    }

    pub fn ready(&self) -> bool {
        self.missing.is_empty() && self.problems.is_empty()
    }

    /// The name a row shows: the mod an update replaces, the draft's name, or nothing yet.
    pub fn title(&self) -> String {
        if let Some(r) = self.replaces.as_ref().filter(|r| !r.1.is_empty()) {
            return r.1.clone();
        }
        if self.name.is_empty() { L!("Без названия") } else { self.name.clone() }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tab {
    Mods,
    #[default]
    Drafts,
}

/// What the catalog offers the form (views/creator.ts options()).
#[derive(Default, Clone)]
pub struct Options {
    pub subcats: HashMap<String, Vec<(String, String)>>,
    pub tags: HashMap<String, Vec<(String, String)>>,
    pub slot_tags: HashMap<String, Vec<String>>,
    pub authors: Vec<String>,
    pub sources: Vec<String>,
}

/// options() out of the catalog's answer, for the categories the form offers.
pub fn options_from(v: &Value, categories: &[String]) -> Options {
    let c = &v["constants"];
    let mut o = Options::default();
    for id in categories {
        if let Some(map) = c["TAG_CONFIGS"][id.as_str()]["map"].as_object() {
            let list: Vec<(String, String)> = map.iter().map(|(k, l)| (k.clone(), l.as_str().unwrap_or(k).to_string())).collect();
            let slots = match c["slotTags"][id.as_str()].as_array() {
                Some(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
                None => list.iter().map(|(k, _)| k.clone()).filter(|k| !SLOT_EXCLUDE.contains(&k.as_str())).collect(),
            };
            o.slot_tags.insert(id.clone(), slots);
            o.tags.insert(id.clone(), list);
        }
        if let Some(groups) = v["mods"]["modsData"][id.as_str()]["groups"].as_array() {
            let mut list: Vec<(String, String)> = groups
                .iter()
                .filter_map(|g| {
                    let gid = g["id"].as_str().map(str::to_string).or_else(|| g["id"].as_i64().map(|n| n.to_string()))?;
                    let name = g["name"].as_str().unwrap_or(&gid).to_string();
                    Some((gid, name))
                })
                .collect();
            list.sort_by_key(|a| a.1.to_lowercase());
            o.subcats.insert(id.clone(), list);
        }
    }
    let keys = |k: &str| -> Vec<String> {
        let mut v: Vec<String> = c[k].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
        v.sort_by_key(|s| s.to_lowercase());
        v
    };
    o.authors = keys("MOD_AUTHOR");
    o.sources = keys("MOD_SOURCES");
    o
}

/// A send under way: it outlives the window, so it is not the window's.
#[derive(Clone)]
pub struct Sending {
    pub id: String,
    pub name: String,
    pub update: bool,
    pub since: Instant,
}

/// The text fields the wizard and the head use, made once at start.
#[derive(Clone)]
pub struct Inputs {
    pub name: Entity<TextInput>,
    pub description: Entity<TextInput>,
    pub video: Entity<TextInput>,
    pub author: Entity<TextInput>,
    pub author_url: Entity<TextInput>,
    pub extra_name: Entity<TextInput>,
    pub extra_url: Entity<TextInput>,
    pub head_author: Entity<TextInput>,
    pub search: Entity<TextInput>,
    pub labels: [Entity<TextInput>; 3],
    /// hex fields of the style colours: style * 2 + slot
    pub hex: Vec<Entity<TextInput>>,
}

/// The author's desk, one field in Shell.
#[derive(Default)]
pub struct CreatorUi {
    pub open: bool,
    pub open_draft: Option<String>,
    pub drafts: Vec<Draft>,
    pub consent: bool,
    /// the note about the upload rules was closed on this computer
    pub rules_seen: bool,
    pub uploader: bool,
    pub tab: Tab,
    /// a file is being attached or exported, or a draft saved
    pub busy: bool,
    pub opts: Option<Options>,
    pub step: usize,
    pub author: String,
    pub editing_author: bool,
    pub frame: String,
    pub role: String,
    pub category: String,
    pub sort_name: bool,
    pub history_open: bool,
    pub history: Vec<Value>,
    pub history_loading: bool,
    pub history_error: String,
    pub history_filter: usize,
    /// the send under way, or None
    pub sending: Option<Sending>,
    /// what waits for the fields just typed to be saved: the draft, and whether to send or to export it
    pub after_save: Option<(String, bool)>,
    /// what the last failed send said, in full, with the draft it was about
    pub send_error: Option<(String, String)>,
    /// the last accepted send: the mod's name and the pull request
    pub sent: Option<(String, Option<String>)>,
    pub inputs: Option<Inputs>,
}

impl CreatorUi {
    pub fn init(&mut self, cx: &mut Context<Shell>) {
        let mk = |ph: String, cx: &mut Context<Shell>| cx.new(|cx| TextInput::new(ph, cx));
        let head_author = mk(L!("Имя автора"), cx);
        let search = mk(L!("Найти мод"), cx);
        self.author = super::creator_extra::saved_author();
        cx.subscribe(&head_author, |this, input, _: &Changed, cx| {
            let typed = input.read(cx).text().to_string();
            // views/creator.ts setAuthor: a name picked by hand is kept; the one the desk started on is not
            if typed != this.creator.author {
                super::creator_extra::save_author(&typed);
            }
            this.creator.author = typed;
            cx.notify();
        })
        .detach();
        cx.subscribe(&search, |_, _, _: &Changed, cx| cx.notify()).detach();
        let name = mk(L!("Латиницей, с именем героя для мода героя"), cx);
        cx.subscribe(&name, |_, _, _: &Changed, cx| cx.notify()).detach();
        self.inputs = Some(Inputs {
            name,
            description: mk(String::new(), cx),
            video: mk("https://www.youtube.com/watch?v=…".to_string(), cx),
            author: mk(L!("Ник"), cx),
            author_url: mk(L!("Ссылка на профиль (необязательно, https://)"), cx),
            extra_name: mk(L!("Ник"), cx),
            extra_url: mk(L!("Ссылка (необязательно, https://)"), cx),
            head_author,
            search,
            labels: [mk(L!("Название стиля"), cx), mk(L!("Название стиля"), cx), mk(L!("Название стиля"), cx)],
            hex: (0..6)
                .map(|n| {
                    let e = mk("#RRGGBB".to_string(), cx);
                    cx.subscribe(&e, move |this, input, _: &Changed, cx| {
                        let text = input.read(cx).text().to_string();
                        this.creator_hex_changed(n / 2, n % 2, &text, cx);
                    })
                    .detach();
                    e
                })
                .collect(),
        });
    }

    pub fn draft(&self, id: &str) -> Option<&Draft> {
        self.drafts.iter().find(|d| d.id == id)
    }

    /// The draft open in the form.
    pub fn current(&self) -> Option<&Draft> {
        self.open_draft.as_deref().and_then(|id| self.draft(id))
    }

    fn put(&mut self, d: Draft) {
        self.drafts.retain(|x| x.id != d.id);
        self.drafts.insert(0, d);
    }
}

pub fn is_sending(ui: &CreatorUi, id: &str) -> bool {
    ui.sending.as_ref().is_some_and(|s| s.id == id)
}

/// The text field in a box, as `.input` draws it.
pub fn input_box(e: &Entity<TextInput>) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .px(px(12.))
        .py(px(7.))
        .rounded(px(RADIUS_SM))
        .border_1()
        .border_color(border())
        .bg(bg_elev())
        .text_size(px(13.))
        .child(e.clone())
}

/// A labelled field of the form.
pub fn field(label: String) -> gpui::Div {
    div().flex().flex_col().gap(px(6.)).child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(muted()).child(label))
}

impl Shell {
    // ---- opening

    /// views/creator.ts openCreator: the list first, then the window; `draft` opens on that draft.
    pub fn open_creator(&mut self, draft: Option<String>, cx: &mut Context<Self>) {
        self.call("creator:list", vec![], cx, move |this, r, cx| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return this.toast(e, ToastKind::Error, cx),
            };
            this.creator.drafts = v["drafts"].as_array().into_iter().flatten().map(Draft::from_value).collect();
            this.creator.consent = v["consent"]["accepted"].as_bool() == Some(true);
            this.creator.uploader = v["uploader"].as_bool() == Some(true);
            this.creator.rules_seen = super::creator_extra::rules_seen();
            this.creator.open = true;
            this.creator.history_open = false;
            this.creator.step = 0;
            this.creator.open_draft = draft.filter(|id| this.creator.draft(id).is_some());
            if let Some(d) = this.creator.current().cloned() {
                this.creator_fill(&d, cx);
            }
            let account = this.account.as_ref().and_then(|a| a.name.clone()).unwrap_or_default();
            let account_signed = !account.is_empty();
            let listed = this.creator.opts.as_ref().map(|o| o.authors.clone()).unwrap_or_default();
            let start = starting_author(&this.creator.author, &account, &listed);
            this.creator_set_author(start, cx);
            this.creator.tab = if this.creator_published().is_empty() { Tab::Drafts } else { Tab::Mods };
            this.creator_load_extras(cx);
            this.creator_history(false, cx);
            // whether this account may link the name (the head's hint)
            if this.profile.claims.is_none() && account_signed {
                this.ask_my_claims(cx, |_, _| {});
            }
            cx.notify();
        });
    }

    /// The catalog's tags and authors (once per session) and the account's role.
    fn creator_load_extras(&mut self, cx: &mut Context<Self>) {
        if self.creator.opts.is_none() {
            let cats: Vec<String> = self.creator_categories().into_iter().map(|c| c.0).collect();
            self.call("catalog:load", vec![json!(false)], cx, move |this, r, cx| {
                if let Ok(v) = r {
                    let o = options_from(&v, &cats);
                    let account = this.account.as_ref().and_then(|a| a.name.clone()).unwrap_or_default();
                    let a = starting_author(&this.creator.author, &account, &o.authors);
                    this.creator.opts = Some(o);
                    this.creator_set_author(a, cx);
                }
            });
        }
        self.call("settings:get", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.creator.frame = v["account"]["frame"].as_str().unwrap_or("").to_string();
                this.creator.role = v["account"]["label"].as_str().unwrap_or("").to_string();
            }
        });
    }

    fn creator_set_author(&mut self, name: String, cx: &mut Context<Self>) {
        self.creator.author = name.clone();
        if let Some(i) = self.creator.inputs.clone() {
            i.head_author.update(cx, |t, cx| t.set_text(&name, cx));
        }
    }

    /// The categories the form offers: the catalog's own, less the ones the upload page refuses.
    pub fn creator_categories(&self) -> Vec<(String, String)> {
        self.catalog.categories.iter().filter(|c| !NOT_MODS.contains(&c.id.as_str())).map(|c| (c.id.clone(), c.label.to_string())).collect()
    }

    /// published.ts and author-mods.ts: the mods of the author picked, across the catalog.
    pub fn creator_published(&self) -> Vec<Published> {
        let who = self.creator.author.trim();
        if who.is_empty() {
            return vec![];
        }
        let mut seen = std::collections::HashSet::new();
        let mut out = vec![];
        for c in &self.catalog.categories {
            for m in &c.mods {
                if !m.authors.iter().any(|a| same_name(a, who)) || !seen.insert(m.name.to_lowercase()) {
                    continue;
                }
                out.push(Published {
                    name: m.name.to_string(),
                    category: c.id.clone(),
                    category_label: c.label.to_string(),
                    preview: m.preview.clone(),
                    at: m.date,
                    styles: m.styles.len().max(1),
                });
            }
        }
        out
    }

    /// Escape: the history first, then the desk itself; true when it was handled.
    pub fn creator_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.creator.open {
            return false;
        }
        if self.creator.history_open {
            self.creator.history_open = false;
        } else {
            self.creator_close(cx);
        }
        cx.notify();
        true
    }

    pub fn creator_close(&mut self, cx: &mut Context<Self>) {
        self.creator_flush(cx);
        self.creator.open = false;
        self.creator.open_draft = None;
        cx.notify();
    }

    /// The text fields filled from the draft, as a form opens on it.
    pub fn creator_fill(&mut self, d: &Draft, cx: &mut Context<Self>) {
        let Some(i) = self.creator.inputs.clone() else { return };
        let set = |e: &Entity<TextInput>, t: &str, cx: &mut Context<Self>| e.update(cx, |x, cx| x.set_text(t, cx));
        set(&i.name, &d.name, cx);
        set(&i.description, &d.description, cx);
        set(&i.video, &d.video, cx);
        set(&i.author, &d.author, cx);
        set(&i.author_url, &d.author_url, cx);
        set(&i.extra_name, &d.extra_name, cx);
        set(&i.extra_url, &d.extra_url, cx);
        for (n, e) in i.labels.iter().enumerate() {
            set(e, d.styles.get(n).map(|s| s.label.as_str()).unwrap_or(""), cx);
        }
        for (n, e) in i.hex.iter().enumerate() {
            set(e, d.styles.get(n / 2).and_then(|s| s.colors.get(n % 2)).map(String::as_str).unwrap_or(""), cx);
        }
    }

    // ---- saving

    /// Text-field edits not yet persisted on the open draft, without sending a save.
    fn creator_dirty_fields(&self, cx: &Context<Self>) -> Option<(String, Map<String, Value>)> {
        let d = self.creator.current()?;
        let i = self.creator.inputs.as_ref()?;
        // an update's fields are the catalog's own: nothing is typed in its panel
        if d.replaces.is_some() {
            return None;
        }
        let text = |e: &Entity<TextInput>| e.read(cx).text().to_string();
        let mut f = Map::new();
        let name = text(&i.name);
        if name != d.name {
            f.insert("name".into(), json!(name));
        }
        for (k, e, old) in [
            ("description", &i.description, &d.description),
            ("video", &i.video, &d.video),
            ("author", &i.author, &d.author),
            ("authorUrl", &i.author_url, &d.author_url),
            ("extraName", &i.extra_name, &d.extra_name),
            ("extraUrl", &i.extra_url, &d.extra_url),
        ] {
            let t = text(e);
            if &t != old {
                f.insert(k.into(), json!(t));
            }
        }
        // each style's label, with its colours as they are
        let labels: Vec<String> = (0..d.styles.len().min(3)).map(|n| text(&i.labels[n])).collect();
        if d.styles.len() > 1 && labels.iter().zip(&d.styles).any(|(l, s)| *l != s.label) {
            let styles: Vec<Value> = d.styles.iter().enumerate().map(|(n, s)| json!({ "label": labels.get(n).unwrap_or(&s.label), "colors": s.colors })).collect();
            f.insert("styles".into(), json!(styles));
        }
        Some((d.id.clone(), f))
    }

    /// Saves what the text fields hold and the draft does not (the original saves on blur);
    /// true when something went out.
    pub fn creator_flush(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((id, f)) = self.creator_dirty_fields(cx) else { return false };
        if f.is_empty() {
            return false;
        }
        self.creator_change(id, f, cx);
        true
    }

    /// views/creator.ts change: the name held to the catalog's rules, a new hero swapped into it.
    pub fn creator_change(&mut self, id: String, mut fields: Map<String, Value>, cx: &mut Context<Self>) {
        // what is being sent stays as it was when it left
        if is_sending(&self.creator, &id) {
            return;
        }
        let Some(d) = self.creator.draft(&id).cloned() else { return };
        let category = fields.get("category").and_then(Value::as_str).unwrap_or(&d.category).to_string();
        let hero = fields.get("hero").and_then(Value::as_str).unwrap_or(&d.hero).to_string();
        let hero_cat = is_hero_category(&category);
        if let Some(raw) = fields.get("name").and_then(Value::as_str).map(str::to_string) {
            fields.insert("name".into(), json!(name_for(&raw, &hero, hero_cat)));
        }
        if let Some(h) = fields.get("hero").and_then(Value::as_str).filter(|h| !h.is_empty()).map(str::to_string)
            && hero_cat
        {
            let heroes = self.catalog.heroes.clone();
            match (!d.name.is_empty()).then(|| swap_hero(&d.name, &h, &heroes)).flatten() {
                Some(sw) => {
                    fields.insert("name".into(), json!(name_for(&sw, &h, true)));
                }
                None if !fields.contains_key("name") => {
                    fields.insert("name".into(), json!(ensure_hero(&d.name, &h)));
                }
                None => {}
            }
        }
        self.call("creator:save", vec![json!(id), Value::Object(fields)], cx, |this, r, cx| match r {
            Ok(v) => {
                let d = Draft::from_value(&v["draft"]);
                this.creator.put(d.clone());
                if this.creator.open_draft.as_deref() == Some(d.id.as_str()) {
                    this.creator_fill(&d, cx);
                }
                match this.creator.after_save.take_if(|a| a.0 == d.id) {
                    Some((id, true)) => this.creator_send_now(id, cx),
                    Some((id, false)) => this.creator_export_now(id, cx),
                    None => {}
                }
            }
            Err(e) => {
                this.creator.after_save = None;
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }

    /// Fields of the open draft changed by a pick, merged with any pending text-field edits into
    /// one `creator:save` so two saves never race on `draft.json`.
    pub fn creator_set(&mut self, fields: Value, cx: &mut Context<Self>) {
        let (Some(id), Value::Object(f)) = (self.creator.open_draft.clone(), fields) else { return };
        let mut merged = self.creator_dirty_fields(cx).filter(|(did, _)| did == &id).map(|(_, m)| m).unwrap_or_default();
        for (k, v) in f {
            merged.insert(k, v);
        }
        self.creator_change(id, merged, cx);
    }

    pub fn creator_go(&mut self, step: usize, cx: &mut Context<Self>) {
        self.creator_flush(cx);
        self.creator.step = step.min(4);
        cx.notify();
    }

    pub fn creator_open_draft(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.creator_flush(cx);
        self.creator.open_draft = id;
        self.creator.step = 0;
        if let Some(d) = self.creator.current().cloned() {
            self.creator_fill(&d, cx);
        }
        cx.notify();
    }

    // ---- actions of the list

    pub fn creator_new(&mut self, cx: &mut Context<Self>) {
        let listed = self.creator.opts.as_ref().map(|o| o.authors.clone()).unwrap_or_default();
        let who = if self.creator.author.is_empty() { self.account.as_ref().and_then(|a| a.name.clone()).unwrap_or_default() } else { self.creator.author.clone() };
        let (author, mode) = draft_author(&who, &listed);
        let fields = if author.is_empty() { json!({ "authorMode": mode }) } else { json!({ "author": author, "authorMode": mode }) };
        self.call("creator:save", vec![Value::Null, fields], cx, |this, r, cx| match r {
            Ok(v) => {
                let d = Draft::from_value(&v["draft"]);
                this.creator.put(d.clone());
                this.creator_open_draft(Some(d.id), cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/creator.ts startUpdate: the draft started for this mod, or a new one around it.
    pub fn creator_start_update(&mut self, category: String, name: String, cx: &mut Context<Self>) {
        if let Some(d) = self.creator.drafts.iter().find(|d| d.replaces.as_ref().is_some_and(|r| r.0 == category && same_mod(&r.1, &name))).cloned() {
            return self.creator_open_draft(Some(d.id), cx);
        }
        let card = self.catalog.categories.iter().find(|c| c.id == category).and_then(|c| c.mods.iter().find(|m| m.name.as_ref() == name.as_str()));
        let Some(card) = card else { return self.toast(L!("Этого мода больше нет в каталоге"), ToastKind::Error, cx) };
        let group = card.group_id.clone();
        let keys: Vec<String> = self.creator.opts.as_ref().and_then(|o| o.tags.get(&category)).map(|t| t.iter().map(|x| x.0.clone()).collect()).unwrap_or_default();
        let tags: Map<String, Value> = card.tags.iter().filter(|t| keys.contains(&t.to_string())).map(|t| (t.to_string(), json!(true))).collect();
        let hero = if is_hero_category(&category) { hero_in(&name, &self.catalog.heroes).unwrap_or_default() } else { String::new() };
        // an update sends no author, so the credits are skipped; replaces makes it an update
        let mut f = json!({ "name": name, "category": category, "hero": hero, "tags": tags, "authorMode": "skip", "replaces": { "category": category, "name": name } });
        if let Some(g) = group {
            f["subcategory"] = json!(g);
        }
        self.creator.busy = true;
        self.call("creator:save", vec![Value::Null, f], cx, |this, r, cx| {
            this.creator.busy = false;
            match r {
                Ok(v) => {
                    let d = Draft::from_value(&v["draft"]);
                    this.creator.put(d.clone());
                    this.creator_open_draft(Some(d.id), cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    /// views/library/record-actions.ts publishRecord: a draft around a mod of My mods, opened.
    pub fn creator_from_record(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.call("creator:fromRecord", vec![json!(id)], cx, move |this, r, cx| match r {
            Ok(v) => {
                let draft = v["draft"]["id"].as_str().map(str::to_string);
                this.open_creator(draft, cx);
            }
            Err(e) => this.toast(format!("{name}: {e}"), ToastKind::Error, cx),
        });
    }

    pub fn creator_accept(&mut self, cx: &mut Context<Self>) {
        self.creator.busy = true;
        self.call("creator:accept", vec![], cx, |this, r, cx| {
            this.creator.busy = false;
            match r {
                Ok(v) => this.creator.consent = v["consent"]["accepted"].as_bool() == Some(true),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    pub fn creator_attach(&mut self, id: String, style: usize, picture: bool, cx: &mut Context<Self>) {
        if is_sending(&self.creator, &id) {
            return;
        }
        self.creator_flush(cx);
        self.creator.busy = true;
        self.call("creator:attach", vec![json!(id), json!(style), json!(if picture { "picture" } else { "vpk" })], cx, |this, r, cx| {
            this.creator.busy = false;
            match r {
                Ok(v) if v["draft"].is_object() => {
                    let d = Draft::from_value(&v["draft"]);
                    this.creator.put(d);
                }
                Ok(_) => {}
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    pub fn creator_export(&mut self, id: String, cx: &mut Context<Self>) {
        if self.creator_flush(cx) {
            self.creator.after_save = Some((id, false));
        } else {
            self.creator_export_now(id, cx);
        }
    }

    fn creator_export_now(&mut self, id: String, cx: &mut Context<Self>) {
        self.creator.busy = true;
        self.call("creator:export", vec![json!(id)], cx, |this, r, cx| {
            this.creator.busy = false;
            match r {
                Ok(v) if v["cancelled"] != true => {
                    let mb = v["size"].as_f64().unwrap_or(0.) / 1024. / 1024.;
                    this.toast(L!("Архив сохранён · {0} МБ", format!("{mb:.1}")), ToastKind::Ok, cx);
                }
                Ok(_) => {}
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    pub fn creator_remove(&mut self, id: String, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if is_sending(&self.creator, &id) {
            return;
        }
        let name = self.creator.draft(&id).map(|d| d.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| L!("Без названия"));
        let d = crate::dialog::Dialog::confirm(L!("Удалить черновик «{0}»?", name), L!("Удалить"), true, move |this, cx| {
            let id = id.clone();
            this.call("creator:remove", vec![json!(id.clone())], cx, move |this, r, cx| match r {
                Ok(_) => {
                    this.creator.drafts.retain(|d| d.id != id);
                    this.creator.open_draft = None;
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
        self.open_dialog(d.under(L!("Вернуть его не получится.")), window, cx);
    }

    pub fn creator_history(&mut self, show: bool, cx: &mut Context<Self>) {
        if show {
            self.creator.history_open = true;
        }
        self.creator.history_loading = true;
        self.creator.history_error.clear();
        self.call("creator:history", vec![], cx, |this, r, _| {
            this.creator.history_loading = false;
            match r {
                Ok(v) => this.creator.history = v["items"].as_array().cloned().unwrap_or_default(),
                Err(e) => {
                    this.creator.history.clear();
                    this.creator.history_error = e;
                }
            }
        });
        cx.notify();
    }

    // ---- sending

    /// The button: what was typed and not saved yet goes into the draft first, then the draft goes.
    pub fn creator_send(&mut self, id: String, cx: &mut Context<Self>) {
        if self.creator_flush(cx) {
            self.creator.after_save = Some((id, true));
        } else {
            self.creator_send_now(id, cx);
        }
    }

    /// views/creator.ts uploadDraft. No timeout of the window's own and no retry: the core waits
    /// for the answer as long as it takes, and the first try may have made the pull request.
    fn creator_send_now(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(d) = self.creator.draft(&id).cloned() else { return };
        if !may_send(self.creator.uploader, self.creator.consent, d.missing.len(), d.problems.len(), self.creator.sending.is_some(), self.creator.busy) {
            return;
        }
        let update = d.replaces.is_some();
        let name = d.title();
        self.creator.send_error = None;
        self.creator.sending = Some(Sending { id: id.clone(), name: name.clone(), update, since: Instant::now() });
        // a clock for the elapsed seconds, until the answer comes
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            match this.update(cx, |this, cx| {
                cx.notify();
                this.creator.sending.is_some()
            }) {
                Ok(true) => {}
                _ => break,
            }
        })
        .detach();
        cx.notify();
        self.call("creator:upload", vec![json!(id.clone())], cx, move |this, r, cx| {
            this.creator.sending = None;
            match r {
                Err(e) => {
                    // the draft stays as it is; the whole text stays in the window until the next try
                    this.creator.send_error = Some((id.clone(), e.clone()));
                    this.toast(L!("Не отправилось: {0}", e), ToastKind::Error, cx);
                }
                Ok(v) => {
                    let url = v["url"].as_str().map(str::to_string);
                    this.creator.sent = Some((name.clone(), url));
                    this.toast(if update { L!("Обновление отправлено на модерацию") } else { L!("Мод отправлен на модерацию") }, ToastKind::Ok, cx);
                    // the catalog has it now, so the local draft has done its job
                    let gone = id.clone();
                    this.call("creator:remove", vec![json!(gone.clone())], cx, move |this, r, cx| match r {
                        Ok(_) => {
                            this.creator.drafts.retain(|d| d.id != gone);
                            if this.creator.open_draft.as_deref() == Some(gone.as_str()) {
                                this.creator.open_draft = None;
                            }
                        }
                        Err(e) => this.toast(L!("Мод отправлен, но черновик не удалился: {0}", e), ToastKind::Error, cx),
                    });
                    // the row of the mod gets its "on moderation" chip from the catalog's record
                    this.creator_history(false, cx);
                }
            }
        });
    }

    // ---- drawing

    pub fn creator_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.creator.open {
            return None;
        }
        let open = self.creator.current().cloned();
        let title = match &open {
            Some(d) if d.replaces.is_some() => L!("Обновление: {0}", d.replaces.as_ref().map(|r| r.1.clone()).unwrap_or_default()),
            Some(d) if !d.name.is_empty() => d.name.clone(),
            Some(_) => L!("Новый мод"),
            None => L!("Кабинет автора"),
        };
        let back = open.as_ref().map(|_| if self.creator.tab == Tab::Mods { L!("Мои моды") } else { L!("Черновики") });
        let top = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .mb(px(14.))
            .children(back.map(|b| {
                btn("creatorBackBtn", Btn::Ghost, Size::Sm, Some("arrow_back"), b).on_click(cx.listener(|this, _, _, cx| this.creator_open_draft(None, cx)))
            }))
            .child(div().flex_1().min_w_0().font_family(HEAD).text_size(px(18.)).font_weight(FontWeight::BOLD).truncate().child(title))
            .child(btn("creatorHistoryBtn", Btn::Ghost, Size::Sm, Some("history"), L!("История")).on_click(cx.listener(|this, _, _, cx| this.creator_history(true, cx))))
            .child(
                div()
                    .id("modalCloseBtn")
                    .size(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .lit(surface_hover(), None)
                    .child(icon("close", 18.))
                    .on_click(cx.listener(|this, _, _, cx| this.creator_close(cx))),
            );
        let content = match &open {
            Some(d) if d.replaces.is_some() => self.creator_update_panel(d, cx),
            Some(d) => self.creator_wizard(d, cx),
            None => self.creator_home(cx),
        };
        let mut layer = crate::toast_tray::covering()
            .id("creatorOverlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x030306db))
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| this.creator_close(cx)))
            .child(
                div()
                    .id("creatorBox")
                    .w(px(1000.))
                    .max_w_full()
                    .h(px(700.))
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .pt(px(22.))
                    .px(px(26.))
                    .pb(px(20.))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(win_edge())
                    .rounded(px(RADIUS_LG))
                    .shadow(win_light())
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(top)
                    .child(div().id("creatorBody").flex_1().min_w_0().min_h_0().overflow_y_scroll().child(content)),
            );
        if self.creator.history_open {
            layer = layer.child(self.creator_history_panel(cx));
        }
        // one note at a time: the rules, then the terms
        if !self.creator.rules_seen {
            layer = layer.child(self.creator_rules(cx));
        } else if !self.creator.consent {
            layer = layer.child(self.creator_consent(cx));
        }
        Some(layer.into_any_element())
    }

    /// RulesNotice.tsx: where the catalog's upload rules are, shown once when the desk first opens.
    fn creator_rules(&mut self, cx: &mut Context<Self>) -> AnyElement {
        crate::toast_tray::covering()
            .id("creatorRulesScrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x030306e6))
            .occlude()
            .child(
                div()
                    .id("creatorRules")
                    .w(px(520.))
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(win_edge())
                    .rounded(px(RADIUS_LG)).shadow(win_light())
                    .text_size(px(TEXT_SM))
                    .child(div().flex().items_center().gap(px(8.)).font_family(HEAD).text_size(px(16.)).font_weight(FontWeight::BOLD).child(icon("policy", 18.)).child(L!("Правила загрузки")))
                    .child(div().text_color(muted()).child(L!("Перед загрузкой мода прочитай правила каталога: что можно загружать и что модерация не примет. Это займёт пару минут.")))
                    .child(
                        div().flex().child(
                            div()
                                .id("creatorRulesLink")
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_color(primary())
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(L!("Открыть правила загрузки"))
                                .child(icon("open_in_new", 16.))
                                .on_click(cx.listener(|this, _, _, cx| this.open_external(super::creator_extra::rules_url(crate::i18n::lang()), cx))),
                        ),
                    )
                    .child(div().flex().justify_end().mt(px(6.)).child(btn("creatorRulesBtn", Btn::Primary, Size::Md, None, L!("Понятно")).on_click(cx.listener(|this, _, _, cx| {
                        super::creator_extra::mark_rules_seen();
                        this.creator.rules_seen = true;
                        cx.notify();
                    })))),
            )
            .into_any_element()
    }

    /// Consent.tsx: the upload terms, shown once.
    fn creator_consent(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let li = |t: String| div().flex().gap(px(8.)).child(div().text_color(primary()).child("•")).child(div().flex_1().min_w_0().child(t));
        let busy = self.creator.busy;
        crate::toast_tray::covering()
            .id("creatorConsentScrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x030306e6))
            .occlude()
            .child(
                div()
                    .id("creatorConsent")
                    .w(px(520.))
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(win_edge())
                    .rounded(px(RADIUS_LG)).shadow(win_light())
                    .text_size(px(TEXT_SM))
                    .child(div().flex().items_center().gap(px(8.)).font_family(HEAD).text_size(px(16.)).font_weight(FontWeight::BOLD).child(icon("gavel", 18.)).child(L!("Перед загрузкой")))
                    .child(div().child(L!("Моды, отправленные из приложения, публикуются в каталоге D2PFX. Отправляя мод, ты подтверждаешь, что:")))
                    .child(li(L!("ты автор мода или вправе его распространять, и в нём нет чужой работы без разрешения;")))
                    .child(li(L!("каталог может бесплатно хранить и раздавать мод, а он выходит под Content License каталога;")))
                    .child(li(L!("автор каталога может отправлять жалобы на нелегальные копии, зеркала и платные перепродажи;")))
                    .child(li(L!("все права на мод остаются у тебя, и ты можешь попросить изменить или удалить его в любое время;")))
                    .child(li(L!("ресурсы Valve внутри мода остаются собственностью Valve.")))
                    .child(div().text_size(px(12.)).text_color(muted()).child(L!("Ник, дата и технический отпечаток отправки записываются в публичном pull request каталога.")))
                    .child(
                        div().flex().justify_end().mt(px(6.)).child(
                            btn("creatorConsentBtn", Btn::Primary, Size::Md, None, L!("Принимаю условия"))
                                .when(busy, |d| d.opacity(0.5))
                                .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.creator_accept(cx)))),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// CreatorModal.tsx's list view: the head, the two tabs and the one on screen.
    fn creator_home(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.creator.tab;
        let tabs = div()
            .flex()
            .gap(px(8.))
            .mb(px(14.))
            .child(fchip("creatorTab-mods", Some("storefront"), L!("Мои моды в каталоге"), tab == Tab::Mods).on_click(cx.listener(|this, _, _, cx| {
                this.creator.tab = Tab::Mods;
                cx.notify();
            })))
            .child(
                fchip("creatorTab-drafts", Some("edit_note"), format!("{} {}", L!("Черновики"), self.creator.drafts.len()), tab == Tab::Drafts).on_click(cx.listener(|this, _, _, cx| {
                    this.creator.tab = Tab::Drafts;
                    cx.notify();
                })),
            );
        let body = if tab == Tab::Mods { self.creator_my_mods(cx) } else { self.creator_drafts(cx) };
        div().flex().flex_col().child(self.creator_head(cx)).child(tabs).child(body).into_any_element()
    }

    /// Header.tsx: who is signed in, with the role, the author's name, and the tab's numbers.
    fn creator_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let look = role_look(&self.creator.frame);
        let tint = look.card.map(gpui::rgb);
        let chip = look.chip.map(gpui::rgb).unwrap_or_else(primary);
        let account = self.account.as_ref().and_then(|a| a.name.clone());
        let avatar = self.account.as_ref().and_then(|a| a.avatar.clone());
        let listed = self.creator.opts.as_ref().map(|o| o.authors.clone()).unwrap_or_default();
        let who = self.creator.author.trim().to_string();
        let known = !who.is_empty() && !known_author(&who, &listed).is_empty();
        let linked = known && account.as_ref().is_some_and(|a| same_name(&who, a));
        let fresh = !who.is_empty() && !listed.is_empty() && !known;
        let editing = self.creator.editing_author;
        let input = self.creator.inputs.clone().map(|i| i.head_author);
        let role = self.creator.role.clone();

        let identity = match &account {
            Some(name) => div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().font_weight(FontWeight::BOLD).text_size(px(16.)).child(name.clone()))
                .when(!role.is_empty(), |d| {
                    d.child(div().px(px(9.)).py(px(2.)).rounded_full().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).bg(alpha(chip, 0.18)).text_color(chip).child(role))
                })
                .child(btn("creatorProfile", Btn::Plain, Size::Sm, Some("account_circle"), L!("Мой профиль")).on_click(cx.listener(|this, _, _, cx| {
                    this.creator_close(cx);
                    this.go(Page::Profile, cx);
                }))),
            None => div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().font_weight(FontWeight::BOLD).child(L!("Не выполнен вход")))
                .child(btn("creatorSignIn", Btn::Plain, Size::Sm, Some("login"), L!("Войти через Discord")).on_click(cx.listener(|this, _, _, cx| this.profile_sign_in(cx)))),
        };
        let author_row = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().text_size(px(12.5)).text_color(muted()).child(L!("Автор в каталоге:")))
            .map(|d| {
                if linked && !editing {
                    d.child(div().font_weight(FontWeight::BOLD).child(who.clone()))
                        .child(div().flex().items_center().gap(px(4.)).text_size(px(12.)).text_color(installed()).child(icon("check_circle", 14.)).child(L!("связан")))
                        .child(btn("creatorAuthorEdit", Btn::Ghost, Size::Xs, None, L!("изменить")).on_click(cx.listener(|this, _, window, cx| {
                            this.creator.editing_author = true;
                            if let Some(i) = this.creator.inputs.clone() {
                                i.head_author.read(cx).focus_handle.clone().focus(window, cx);
                            }
                            cx.notify();
                        })))
                } else {
                    d.children(input.map(|i| input_box(&i).max_w(px(260.))))
                        .when(fresh, |d| d.child(div().text_size(px(12.)).text_color(warning()).child(L!("новый автор"))))
                        .when(who.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(muted()).child(L!("впиши имя автора"))))
                        .when(editing, |d| {
                            d.child(btn("creatorAuthorDone", Btn::Ghost, Size::Xs, Some("check"), L!("Готово")).on_click(cx.listener(|this, _, _, cx| {
                                this.creator.editing_author = false;
                                cx.notify();
                            })))
                        })
                }
            });

        let stat = |n: usize, label: String, col: gpui::Rgba| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .min_w(px(90.))
                .child(div().font_family(HEAD).text_size(px(20.)).font_weight(FontWeight::EXTRA_BOLD).text_color(col).child(n.to_string()))
                .child(div().text_size(px(11.)).text_color(muted()).child(label))
        };
        let stats = if self.creator.tab == Tab::Mods {
            let (mods, moderation, rejected) = published_stats(self.creator_published().len(), &self.creator.history);
            div().flex().gap(px(14.)).child(stat(mods, L!("Моды в каталоге"), text())).child(stat(moderation, L!("Обновления на модерации"), warning())).child(stat(rejected, L!("Отклонены"), danger()))
        } else {
            let ready = self.creator.drafts.iter().filter(|d| d.ready()).count();
            let updates = self.creator.drafts.iter().filter(|d| d.replaces.is_some()).count();
            div().flex().gap(px(14.)).child(stat(self.creator.drafts.len(), L!("Черновики"), text())).child(stat(ready, L!("Готовы к отправке"), installed())).child(stat(updates, L!("Из них обновления"), text()))
        };
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .mb(px(14.))
            .p(px(16.))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(tint.map(|t| alpha(t, 0.5)).unwrap_or_else(border))
            .bg(tint.map(|t| alpha(t, 0.10)).unwrap_or_else(surface))
            .child(
                div()
                    .size(px(52.))
                    .flex_none()
                    .rounded_full()
                    .overflow_hidden()
                    .border_2()
                    .border_color(tint.unwrap_or_else(primary))
                    .bg(surface_hover())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(match avatar {
                        Some(a) => crate::cover_of(Some(a), gpui::Corners::all(px(26.))),
                        None => icon("person", 26.).into_any_element(),
                    }),
            )
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(8.)).child(identity).child(author_row).when(known && account.is_some() && self.claim_needs_role(), |d| d.child(super::profile::claim_role_hint())))
            .child(stats)
            .into_any_element()
    }

    /// DraftList: the new-draft tile, the drafts as tiles, and what the last send gave.
    fn creator_drafts(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let sending = self.creator.sending.clone();
        let mut tiles: Vec<AnyElement> = vec![];
        let new_busy = self.creator.busy;
        tiles.push(
            div()
                .id("creatorNewBtn")
                .w(px(210.))
                .h(px(180.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_dashed()
                .border_color(border_strong())
                .when(new_busy, |d| d.opacity(0.5))
                .when(!new_busy, |d| d.cursor_pointer().lit(surface_hover(), None).on_click(cx.listener(|this, _, _, cx| this.creator_new(cx))))
                .child(icon("add", 28.).text_color(primary()))
                .child(div().font_weight(FontWeight::BOLD).child(L!("Новый мод")))
                .child(div().px(px(12.)).text_size(px(11.5)).text_color(muted()).child(L!("Черновик сохраняется сам, пока ты пишешь")))
                .into_any_element(),
        );
        let drafts = self.creator.drafts.clone();
        let cats = self.creator_categories();
        for d in drafts {
            let id = d.id.clone();
            let ready = d.ready();
            let cat = cats.iter().find(|c| c.0 == d.category).map(|c| c.1.clone()).unwrap_or(d.category.clone());
            let sent_now = is_sending(&self.creator, &d.id);
            let pic = match d.pictures.first().cloned().flatten() {
                Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(0.))),
                None => div().size_full().flex().items_center().justify_center().child(icon("image", 28.).text_color(faint())).into_any_element(),
            };
            let state = if sent_now { L!("Отправляю…") } else if ready { L!("готов") } else { L!("не хватает: {0}", d.missing.len() + d.problems.len()) };
            let state_icon = if sent_now { "hourglass_top" } else if ready { "check_circle" } else { "pending" };
            tiles.push(
                div()
                    .id(gpui::SharedString::from(format!("creatorDraft-{id}")))
                    .w(px(210.))
                    .h(px(180.))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(border())
                    .bg(surface())
                    .cursor_pointer()
                    .lit(surface_hover(), Some(border_strong()))
                    .on_click(cx.listener(move |this, _, _, cx| this.creator_open_draft(Some(id.clone()), cx)))
                    .child(div().h(px(100.)).w_full().flex_none().overflow_hidden().child(pic))
                    .child(
                        div()
                            .p(px(10.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_size(px(11.))
                                    .when(d.replaces.is_some(), |r| r.child(icon("sync_alt", 13.).text_color(primary())).child(div().text_color(primary()).child(L!("обновление"))))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .text_color(if ready { installed() } else { warning() })
                                            .child(icon(state_icon, 13.))
                                            .child(state),
                                    ),
                            )
                            .child(div().font_weight(FontWeight::BOLD).text_size(px(13.)).truncate().child(d.title()))
                            .child(div().text_size(px(11.)).text_color(muted()).truncate().child(cat)),
                    )
                    .into_any_element(),
            );
        }
        let mut col = div().flex().flex_col().gap(px(12.));
        if let Some(s) = sending {
            col = col.child(self.creator_sending_note(&s));
        }
        if let Some((name, url)) = self.creator.sent.clone() {
            col = col.child(self.creator_sent_note(name, url, cx));
        }
        col.child(div().flex().flex_wrap().gap(px(14.)).children(tiles))
            .when(self.creator.drafts.is_empty(), |d| d.child(div().text_color(muted()).child(L!("Черновиков пока нет"))))
            .into_any_element()
    }

    /// The send under way, in the original's words, with the seconds it has taken.
    pub fn creator_sending_note(&self, s: &Sending) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .p(px(12.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(alpha(primary(), 0.4))
            .bg(primary_dim())
            .child(icon("cloud_upload", 18.).text_color(primary()))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} {} · {} {}", L!("Отправляю…"), s.name, s.since.elapsed().as_secs(), L!("с"))))
            .child(div().flex_1().min_w_0().text_size(px(11.5)).text_color(muted()).child(L!("Отправка идёт через API каталога: каждый стиль уходит своим zip с одним VPK, рядом WebP-превью 854×480. Архив для ведущего собирается так же, как у PreMod.")))
            .into_any_element()
    }

    /// The accepted send: the mod and a link to its pull request.
    pub fn creator_sent_note(&mut self, name: String, url: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .p(px(12.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(alpha(installed(), 0.4))
            .child(icon("check_circle", 18.).text_color(installed()))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{}: {}", L!("Мод отправлен на модерацию"), name)))
            .children(url.map(|u| {
                let shown = u.clone();
                div()
                    .id("creatorSentLink")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(primary())
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.open_external(&u, cx)))
                    .child(shown)
            }))
            .into_any_element()
    }
}

/// Whether the category's mods carry a video preview (views/creator.ts VIDEO_CATS).
pub fn takes_video(category: &str) -> bool {
    VIDEO_CATS.contains(&category)
}
