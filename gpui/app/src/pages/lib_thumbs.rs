//! Where a My mods tile's picture comes from (renderer/library/thumbs.ts, ui/thumb.ts): the
//! record's own, the catalog's, then the wiki stand-in with the mod's own art, and only then a
//! glyph. What decides it is read once per `mods:list` (`ThumbSrc`); the choice is cached and the
//! picture asked for once, a failure is remembered (Slot::Missing).

use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyElement, Context, Image};
use serde_json::{json, Value};

use crate::data::{picture_rel, CatalogData, ModCard};
use crate::icons::icon;
use crate::item_gems::Rgb;
use crate::previews::{self, from_data_uri, Slot};
use crate::theme::*;
use crate::Shell;

/// What a record, a pack's member or a foreign file says about its picture.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct ThumbSrc {
    pub category_id: String,
    pub name: String,
    pub style_label: Option<String>,
    pub file_ref: Option<String>,
    /// its own picture, as the picture store takes it
    pub preview: Option<String>,
    /// the first catalog mod its files were recognised as: name and style label
    pub matched: Option<(String, Option<String>)>,
    pub heroes: Vec<String>,
    /// the mod's own *_dir.vpk, which a picture can be taken out of (ui/thumb.ts modFileRef)
    pub lang_ref: Option<String>,
    pub cursor: bool,
    pub font: bool,
    /// generated.color and generated.set: an arcana the app built
    pub arcana: Option<(Rgb, String)>,
    pub slot: Option<String>,
}

/// arcana:state's sets: each one's picture, where the game has a plain one, and the item's name.
pub type ArcanaArt = std::collections::HashMap<String, (Option<Arc<Image>>, String)>;

fn arcana_art(v: &Value) -> ArcanaArt {
    let one = |a: &Value| Some((text(&a["set"])?, (a["picture"].as_str().and_then(from_data_uri), text(&a["name"]).unwrap_or_default())));
    v["arcanas"].as_array().map(|a| a.iter().filter_map(one).collect()).unwrap_or_default()
}

/// What a tile shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Pic {
    /// a catalog picture, by its path in the picture store
    Rel(String),
    /// a picture fetched by name out of the game, the mod or the wiki (`cosmetics:icons`)
    Chain { key: String, icon: Option<&'static str> },
    Arcana(Rgb, String),
    Glyph(&'static str),
    None,
}

fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

fn rgb(v: &Value) -> Option<Rgb> {
    let n = |i: usize| v.get(i).and_then(Value::as_f64).map(|n| n.round().clamp(0., 255.) as u8);
    Some([n(0)?, n(1)?, n(2)?])
}

/// One record, member or foreign file as `mods:list` gives it.
pub fn src_of(m: &Value) -> ThumbSrc {
    let cat = m["categoryId"].as_str().unwrap_or("");
    let files: Vec<&Value> = m["files"].as_array().into_iter().flatten().collect();
    let lang_ref = files.iter().find_map(|f| {
        let rel = f["relPath"].as_str()?;
        (f["root"] == "lang" && rel.to_lowercase().ends_with("_dir.vpk")).then(|| rel.to_string())
    });
    let g = &m["generated"];
    let kind = m["kind"].as_str().unwrap_or("");
    ThumbSrc {
        category_id: cat.to_string(),
        name: m["name"].as_str().unwrap_or("").to_string(),
        style_label: text(&m["styleLabel"]),
        file_ref: text(&m["fileRef"]),
        preview: m["preview"].as_str().and_then(|p| picture_rel(cat, p)),
        matched: m["match"].as_array().and_then(|a| a.first()).and_then(|x| Some((text(&x["name"])?, text(&x["styleLabel"])))),
        heroes: m["heroNames"].as_array().into_iter().flatten().filter_map(|h| h.as_str().map(str::to_string)).collect(),
        lang_ref,
        cursor: kind == "cursor" || files.iter().any(|f| f["root"] == "cursor"),
        font: kind == "font",
        arcana: rgb(&g["color"]).map(|c| (c, g["set"].as_str().unwrap_or("").to_string())),
        slot: text(&m["slot"]),
    }
}

fn find_card<'a>(catalog: &'a CatalogData, name: &str) -> Option<&'a ModCard> {
    let low = name.to_lowercase();
    catalog.categories.iter().flat_map(|c| c.mods.iter()).find(|m| m.name.to_lowercase() == low)
}

/// ui/thumb.ts catalogPreviewUrl: the catalog's picture for the mod filed under this name and
/// category; its styles have one each.
fn by_name(catalog: &CatalogData, s: &ThumbSrc) -> Option<String> {
    let hit = find_card(catalog, &s.name).filter(|h| h.cat_id == s.category_id)?;
    let label = |l: &str| Some(l.to_string()).filter(|l| !l.is_empty());
    let style = hit
        .styles
        .iter()
        .find(|st| s.file_ref.is_some() && st.file == s.file_ref)
        .or_else(|| hit.styles.iter().find(|st| label(&st.label) == s.style_label));
    style.and_then(|st| st.preview.clone()).or_else(|| hit.preview.clone()).or_else(|| hit.styles.first().and_then(|st| st.preview.clone()))
}

/// ui/thumb.ts catalogPreviewFor: the catalog's picture for a fingerprint match.
fn by_match(catalog: &CatalogData, matched: &(String, Option<String>)) -> Option<String> {
    let hit = find_card(catalog, &matched.0)?;
    if let Some(l) = &matched.1
        && let Some(p) = hit.styles.iter().find(|st| &st.label == l).and_then(|st| st.preview.clone())
    {
        return Some(p);
    }
    hit.preview.clone().or_else(|| hit.styles.first().and_then(|st| st.preview.clone()))
}

/// ui/thumb.ts recPreviewUrl: its own picture, else the catalog's.
pub fn rec_preview(s: &ThumbSrc, catalog: &CatalogData) -> Option<String> {
    s.preview.clone().or_else(|| s.matched.as_ref().and_then(|m| by_match(catalog, m))).or_else(|| by_name(catalog, s))
}

/// ui/thumb.ts wikiFallbackKey: a cursor set, an import that skins one hero, or a bundle of heroes.
fn wiki_fallback(s: &ThumbSrc) -> Option<(String, &'static str)> {
    if s.cursor {
        return Some(("generic:cursor".into(), "arrow_selector_tool"));
    }
    if s.category_id != "imported" || s.heroes.is_empty() {
        return None;
    }
    Some(if s.heroes.len() == 1 { (format!("hero:{}", s.heroes[0]), "person") } else { ("generic:pack".into(), "auto_awesome") })
}

/// ui/thumb.ts pictureChain: the mod's own clip and art, the stand-in, then a model texture.
pub fn picture_chain(lang_ref: Option<&str>, fallback: Option<&str>) -> String {
    let own = |p: &str| lang_ref.map(|r| format!("{p}{r}"));
    [own("modvid:"), own("modart:"), fallback.map(str::to_string), own("modtex:")].into_iter().flatten().collect::<Vec<_>>().join("|")
}

/// thumbs.ts recThumb.
pub fn rec_pic(s: &ThumbSrc, catalog: &CatalogData) -> Pic {
    if let Some((c, set)) = &s.arcana {
        return Pic::Arcana(*c, set.clone());
    }
    if let Some(p) = rec_preview(s, catalog) {
        return Pic::Rel(p);
    }
    let fb = wiki_fallback(s);
    let key = picture_chain(s.lang_ref.as_deref(), fb.as_ref().map(|f| f.0.as_str()));
    if key.is_empty() { Pic::None } else { Pic::Chain { key, icon: fb.map(|f| f.1) } }
}

/// thumbs.ts extThumb: a foreign file, from the catalog's picture when it is recognised, else the
/// portrait of the hero it turned out to be about.
pub fn ext_pic(s: &ThumbSrc, catalog: &CatalogData) -> Pic {
    if s.cursor {
        return Pic::Chain { key: "generic:cursor".into(), icon: Some("arrow_selector_tool") };
    }
    if s.font {
        return Pic::Glyph("text_fields");
    }
    if let Some(p) = s.matched.as_ref().and_then(|m| by_match(catalog, m)) {
        return Pic::Rel(p);
    }
    let (fb, glyph): (Option<String>, &'static str) = match s.heroes.len() {
        0 => (None, "folder_zip"),
        1 => (Some(format!("hero:{}", s.heroes[0])), "person"),
        _ => (Some("generic:pack".into()), "auto_awesome"),
    };
    let key = picture_chain(s.lang_ref.as_deref(), fb.as_deref());
    if key.is_empty() { Pic::Glyph(glyph) } else { Pic::Chain { key, icon: Some(glyph) } }
}

/// Which of the tile's choices a cache entry is.
#[derive(Clone, Copy)]
pub enum Want {
    /// the whole chain (a row, a member's row)
    Rec,
    /// a foreign file
    Ext,
    /// a pack's cell: the preview alone
    Cell,
}

impl Shell {
    /// The choice for a source, worked out once per list and catalog.
    pub fn thumb_pic(&mut self, key: &str, want: Want) -> Pic {
        if self.lib.thumb_for != self.catalog.total {
            self.lib.thumb_for = self.catalog.total;
            self.lib.thumb_cache.clear();
        }
        let at = format!("{}{key}", ["r:", "e:", "c:"][want as usize]);
        if let Some(p) = self.lib.thumb_cache.get(&at) {
            return p.clone();
        }
        let pic = match self.lib.thumb_src.get(key) {
            None => Pic::None,
            Some(s) => match want {
                Want::Rec => rec_pic(s, &self.catalog),
                Want::Ext => ext_pic(s, &self.catalog),
                Want::Cell => rec_preview(s, &self.catalog).map_or(Pic::None, Pic::Rel),
            },
        };
        self.lib.thumb_cache.insert(at, pic.clone());
        pic
    }

    /// A picture by its chain key (`cosmetics:icons`): there now, or asked for once and drawn when it
    /// comes. The wiki's stand-ins are waited for, so this is not the quick form.
    fn chain_picture(&mut self, key: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let slot = format!("chain:{key}");
        match previews::want(&mut self.previews.slots, &slot, std::time::Instant::now()) {
            previews::Want::Draw(i) => return Some(i),
            previews::Want::Wait => return None,
            previews::Want::Fetch => {}
        }
        let backend = self.backend.clone();
        let name = key.to_string();
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let a = backend.call("cosmetics:icons", vec![json!([name.clone()]), json!(false)]).ok()?;
                    from_data_uri(a["pictures"][&name].as_str()?)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.previews.slots.insert(slot, Slot::arrived(got));
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// The wiki did not have the hero, or did not answer: the portrait out of the game.
    fn chain_portrait(&mut self, key: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let hero = key.split('|').find_map(|k| k.strip_prefix("hero:"))?;
        if matches!(self.previews.slots.get(&format!("chain:{key}")), None | Some(Slot::Loading)) {
            return None;
        }
        if self.items.is_none() && !self.items_loading && !self.lib.items_asked {
            self.lib.items_asked = true;
            self.load_items(cx);
        }
        let id = crate::items_data::hero_id_of(hero, self.items.as_ref()?)?;
        self.portrait(&id, cx)
    }

    /// Asked once, when the first built arcana's tile is drawn.
    fn ask_arcana(&mut self, cx: &mut Context<Self>) {
        if self.lib.arcana_asked {
            return;
        }
        self.lib.arcana_asked = true;
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let read = async move { backend.call("arcana:state", vec![]).map(|v| arcana_art(&v)) };
            let got = cx.background_executor().spawn(read).await;
            let _ = this.update(cx, |this, cx| {
                this.lib.arcana = got.ok();
                cx.notify();
            });
        })
        .detach();
    }

    /// Thumb.tsx ArcanaThumb: the set's art in the record's colour, or the item's own icon where the
    /// game keeps no plain picture of it. Tinted off the UI thread so decoding/re-encoding never stalls a frame.
    fn arcana_tile(&mut self, colour: Rgb, set: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let slot = format!("arcana:{set}:{colour:?}");
        match self.previews.slots.get(&slot) {
            Some(Slot::Ready(i)) => return Some(i.clone()),
            Some(_) => return None,
            None => {}
        }
        let (art, name) = self.lib.arcana.as_ref()?.get(set)?.clone();
        let base = match art {
            Some(i) => i,
            None => self.item_icon(&name, cx)?,
        };
        self.previews.slots.insert(slot.clone(), Slot::Loading);
        let set_name = set.to_string();
        cx.spawn(async move |this, cx| {
            let out = cx
                .background_executor()
                .spawn(async move { super::studio_arcana::coloured(&base, colour, &set_name).unwrap_or(base) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.previews.slots.insert(slot, Slot::arrived(Some(out)));
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// A tile's content. `glyph` stands in while there is no picture; none means an empty box.
    pub fn pic_view(&mut self, pic: &Pic, glyph: Option<&'static str>, radius: f32, cx: &mut Context<Self>) -> AnyElement {
        let glyphed = |g: &'static str| icon(g, 20.).text_color(faint()).into_any_element();
        let corners = gpui::Corners::all(px(radius));
        match pic {
            Pic::Rel(r) => self.cover_in(Some(r), radius, cx),
            Pic::Chain { key, icon: i } => match self.chain_picture(key, cx).or_else(|| self.chain_portrait(key, cx)) {
                Some(img) => crate::cover_of(Some(img), corners),
                None => i.or(glyph).map_or_else(|| div().size_full().into_any_element(), glyphed),
            },
            Pic::Arcana(colour, set) => {
                self.ask_arcana(cx);
                match self.arcana_tile(*colour, set, cx) {
                    Some(img) => crate::cover_of(Some(img), corners),
                    None => glyphed("palette"),
                }
            }
            Pic::Glyph(g) => glyphed(g),
            Pic::None => match glyph {
                Some(g) => glyphed(g),
                None => self.cover_in(None, radius, cx),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_puts_the_mods_own_art_before_the_stand_in_and_its_texture_after() {
        assert_eq!(picture_chain(Some("pak24_dir.vpk"), Some("hero:Axe")), "modvid:pak24_dir.vpk|modart:pak24_dir.vpk|hero:Axe|modtex:pak24_dir.vpk");
        assert_eq!(picture_chain(None, Some("generic:pack")), "generic:pack");
        assert_eq!(picture_chain(None, None), "");
    }

    #[test]
    fn a_source_reads_its_lang_pak_cursor_and_heroes() {
        let s = src_of(&json!({
            "categoryId": "imported", "name": "x", "heroNames": ["Axe"],
            "files": [{ "root": "lang", "relPath": "pak24_dir.vpk" }, { "root": "cursor", "relPath": "a.cur" }]
        }));
        assert_eq!(s.lang_ref.as_deref(), Some("pak24_dir.vpk"));
        assert!(s.cursor);
        assert_eq!(s.heroes, vec!["Axe".to_string()]);
        // a cursor set wins over the hero it names
        assert_eq!(wiki_fallback(&s).map(|f| f.0), Some("generic:cursor".to_string()));
    }

    #[test]
    fn an_import_of_one_hero_gets_his_portrait_and_a_bundle_the_pack_picture() {
        let one = ThumbSrc { category_id: "imported".into(), heroes: vec!["Axe".into()], ..Default::default() };
        assert_eq!(wiki_fallback(&one), Some(("hero:Axe".to_string(), "person")));
        let many = ThumbSrc { category_id: "imported".into(), heroes: vec!["Axe".into(), "Pudge".into()], ..Default::default() };
        assert_eq!(wiki_fallback(&many), Some(("generic:pack".to_string(), "auto_awesome")));
        let other = ThumbSrc { category_id: "heroes".into(), heroes: vec!["Axe".into()], ..Default::default() };
        assert_eq!(wiki_fallback(&other), None);
    }

    #[test]
    fn a_mod_with_nothing_to_show_has_no_picture_and_a_font_a_glyph() {
        let none = CatalogData::default();
        assert_eq!(rec_pic(&ThumbSrc::default(), &none), Pic::None);
        let font = ThumbSrc { font: true, ..Default::default() };
        assert_eq!(ext_pic(&font, &none), Pic::Glyph("text_fields"));
        let file = ThumbSrc { lang_ref: Some("pak1_dir.vpk".into()), ..Default::default() };
        assert!(matches!(rec_pic(&file, &none), Pic::Chain { key, icon: None } if key == "modvid:pak1_dir.vpk|modart:pak1_dir.vpk|modtex:pak1_dir.vpk"));
    }

    #[test]
    fn a_built_arcana_is_its_set() {
        let s = src_of(&json!({ "generated": { "color": [255, 0, 10], "set": "techies-arcana" } }));
        assert_eq!(rec_pic(&s, &CatalogData::default()), Pic::Arcana([255, 0, 10], "techies-arcana".into()));
    }
}
