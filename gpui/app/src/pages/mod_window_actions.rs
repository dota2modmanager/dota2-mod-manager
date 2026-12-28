//! What the mod window's buttons do (renderer/views/catalog/mod-window.ts, install.ts,
//! catalog/favorites.ts, catalog/modal/SoundList.tsx, MenuPanels.tsx). Core errors go to a toast.

use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::data::ModCard;
use crate::dialog::Dialog;
use crate::pages::mod_window_info::{
    fav_key, is_pack, issue_of, pack_names, sounds_for, target_of, PackEntry, PackRun, PanelItem, Panels, SoundInfo, SoundRow, Sounds,
};
use crate::{L, Shell};

/// The style label a card's look goes into the game as.
fn style_label(card: &ModCard, ix: usize) -> Option<String> {
    card.styles.get(ix).map(|s| s.label.clone())
}

/// install.ts reasons: each reason once, "e (×n)" when it happened more than once.
pub(super) fn reasons(failed: &[String]) -> String {
    let mut counts: Vec<(String, usize)> = vec![];
    for e in failed {
        match counts.iter_mut().find(|(x, _)| x == e) {
            Some((_, n)) => *n += 1,
            None => counts.push((e.clone(), 1)),
        }
    }
    counts.iter().take(2).map(|(e, n)| if *n > 1 { format!("{e} (×{n})") } else { e.clone() }).collect::<Vec<_>>().join("; ")
}

impl Shell {
    /// mod-window.ts openModWindow: the window's state starts afresh, the catalog's own JSON of
    /// the mod is asked for (its links, a pack's members), and a menu background asks the game
    /// for its front page list.
    pub fn mod_info_open(&mut self, card: &ModCard, cx: &mut gpui::Context<Self>) {
        let key = fav_key(&card.cat_id, &card.name);
        self.mod_info.reset(key.clone());
        let custom = card.custom;
        if custom {
            self.mod_info.raw = super::custom_packs::raw_of(&self.custom_packs, &card.name);
        }
        let key2 = key.clone();
        let (cat, name) = (card.cat_id.clone(), card.name.to_string());
        self.call("catalog:load", vec![json!(false)], cx, move |this, r, _| {
            let Ok(v) = r else { return };
            if custom || !this.mod_info.current(&key) {
                return;
            }
            this.mod_info.raw = raw_mod(&v, &cat, &name);
        });
        let key3 = key2.clone();
        let (cat, name) = (card.cat_id.clone(), card.name.to_string());
        self.call("config:state", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                if this.mod_info.current(&key3) {
                    this.mod_info.issue = issue_of(&v, &cat, &name);
                }
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        if card.cat_id == "backgrounds" {
            self.load_menu_panels(key2, cx);
        }
        // PersonButton.tsx: quietly check whether the creator's profile is private (lock glyph)
        if card.cat_id != "tools"
            && !card.is_pack
            && let Some((author, _, _)) = crate::pages::mod_window_info::creator_of(card, &self.catalog)
            && !super::person::is_my_author(&self.profile.settings_raw["account"], &author)
        {
            let lk = super::person::lookup_key(&author);
            let fresh = self
                .profile
                .lookup
                .get(&lk)
                .is_some_and(|(at, _)| super::person::lookup_fresh(*at, super::profile_works::now_ms()));
            if !fresh {
                self.call("people:get", vec![json!(author)], cx, move |this, r, _| {
                    if let Ok(v) = r && !v["error"].is_string() {
                        let prof = (!v["profile"].is_null()).then(|| v["profile"].clone());
                        this.profile.lookup.insert(lk, (super::profile_works::now_ms(), prof));
                    }
                });
            }
        }
    }

    /// mod-window.ts loadMenuPanels: the game's list, into the window it was asked for.
    fn load_menu_panels(&mut self, key: String, cx: &mut gpui::Context<Self>) {
        self.call("menupanels:state", vec![], cx, move |this, r, _| {
            let Ok(v) = r else { return };
            if !this.mod_info.current(&key) {
                return;
            }
            let items: Vec<PanelItem> = v["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| {
                    Some(PanelItem {
                        key: i["key"].as_str()?.to_string(),
                        kind: i["kind"].as_str().unwrap_or("tile").to_string(),
                        title: i["title"].as_str().unwrap_or("").to_string(),
                    })
                })
                .collect();
            if items.is_empty() {
                return;
            }
            let hidden = v["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|i| i["shown"] == false)
                .filter_map(|i| i["key"].as_str().map(str::to_string))
                .collect();
            this.mod_info.panels = Some(Panels { items, hidden, busy: false });
        });
    }

    /// favorites.ts toggleFavorite: the heart turns at once, and the list is written after it. This
    /// copy is the only one on its settings, so the list it holds is the whole of it.
    pub fn toggle_fav_key(&mut self, key: String, cx: &mut gpui::Context<Self>) {
        crate::feel::pop(&format!("fav:{key}"));
        if !self.settings.favorites.remove(&key) {
            self.settings.favorites.insert(key);
        }
        cx.notify();
        self.write_favs(cx);
    }

    /// One write at a time: hearts pressed meanwhile go into the next, so none overtakes another.
    fn write_favs(&mut self, cx: &mut gpui::Context<Self>) {
        if std::mem::replace(&mut self.favs_writing, true) {
            self.favs_again = true;
            return;
        }
        let mut favs: Vec<&String> = self.settings.favorites.iter().collect();
        favs.sort();
        let favs = json!(favs);
        self.call("settings:set", vec![json!("favorites"), favs], cx, |this, r, cx| {
            this.favs_writing = false;
            let again = std::mem::take(&mut this.favs_again);
            match r {
                Ok(_) if again => this.write_favs(cx),
                Ok(_) => {}
                Err(e) => {
                    // the hearts go back to what is on the disk
                    this.toast(e, ToastKind::Error, cx);
                    this.load_settings(cx);
                }
            }
        });
    }

    pub fn toggle_fav_mod(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        let key = fav_key(&m.card.cat_id, &m.card.name);
        self.toggle_fav_key(key, cx);
    }

    /// Social.tsx LikeButton: the like goes to the service, the counts come back whole.
    pub fn toggle_like_mod(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        let card = m.card.clone();
        let (_, mine) = self.likes.of(&card);
        let key = card.count_key();
        self.call("social:mark", vec![json!("like"), json!(key), json!(!mine)], cx, |this, r, cx| match r {
            Ok(_) => {
                this.call("social:state", vec![], cx, |this, r, _| {
                    if let Ok(v) = r {
                        this.likes = crate::data::Likes::from(&v);
                        this.profile.social = v;
                    }
                });
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// Social.tsx FollowButton: toggle follow for an author from the mod window's creator card.
    pub fn toggle_follow_author(&mut self, author: String, cx: &mut gpui::Context<Self>) {
        let on = !self.profile.social["follows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
            .any(|f| super::person::same_name(f, &author));
        self.call("social:mark", vec![json!("follow"), json!(author), json!(on)], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {
                this.call("social:state", vec![], cx, |this, r, _| {
                    if let Ok(v) = r {
                        this.likes = crate::data::Likes::from(&v);
                        this.profile.social = v;
                    }
                });
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// The library record (or pack member) of the open mod in its picked look.
    pub fn open_mod_rec(&self) -> Option<super::mod_window::InstalledHit> {
        let m = self.modal.as_ref()?;
        self.installed_as(&m.card, style_label(&m.card, m.style).as_deref())
    }

    /// install.ts doInstall / installPack: one mod, or the pack's members one after another.
    pub fn install_open_mod(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        if m.installing {
            return;
        }
        let card = m.card.clone();
        let style = m.style;
        if is_pack(self.mod_info.raw.as_ref()) {
            self.pack_install_start(cx);
            return;
        }
        // install.ts: nothing goes into the game until its folder is named
        if card.cat_id != "tools" && !self.settings.dota_path_valid {
            self.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
            return;
        }
        // install.ts: if the mod is waiting in the install queue, ask and drop it from the queue
        let qkey = super::queue::key_of(&card.cat_id, &card.name, style_label(&card, style).as_deref());
        if self.queue.is_queued(&qkey) {
            let name = card.name.to_string();
            self.open_dialog(
                Dialog::confirm(
                    L!("«{0}» уже в списке установки. Поставить сейчас? Из списка он пропадёт.", name),
                    L!("Установить"),
                    false,
                    move |this, cx| {
                        this.queue_drop(&qkey, cx);
                        this.install_over_maps(cx);
                    },
                ),
                window,
                cx,
            );
            return;
        }
        self.install_over_maps(cx);
    }

    /// install.ts: Dota reads one map archive, so a terrain replaces whatever is there. The app's own
    /// passes without a word; another program's is asked about before the download.
    fn install_over_maps(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        if m.card.cat_id != "terrains" {
            return self.install_open_mod_now(cx);
        }
        let key = fav_key(&m.card.cat_id, &m.card.name);
        self.call("mods:mapsOwner", vec![], cx, move |this, r, cx| {
            // the window was closed or shows another mod by now
            if this.modal.as_ref().is_none_or(|m| fav_key(&m.card.cat_id, &m.card.name) != key) {
                return;
            }
            match r.ok().as_ref().and_then(maps_question) {
                Some(text) => {
                    this.dialog = Some(Dialog::confirm(text, L!("Заменить"), false, |this, cx| this.install_open_mod_now(cx)));
                }
                None => this.install_open_mod_now(cx),
            }
        });
    }

    fn install_open_mod_now(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        if m.installing {
            return;
        }
        let card = m.card.clone();
        let style = m.style;
        let Some(mm) = self.modal.as_mut() else { return };
        mm.installing = true;
        let modal_key = fav_key(&card.cat_id, &card.name);
        let payload = install_payload(&card, style);
        let waits = super::queue::can_queue(&self.catalog, &card).then(|| super::queue::queue_entry(&card, style));
        let name = card.name.to_string();
        let is_tool = card.cat_id == "tools";
        let (cat_id, group_id) = (card.cat_id.to_string(), card.group_id.clone());
        // call_raw: mm-core returns `{ error, already: true }` when already installed (owner_mods.rs:295)
        self.call_raw("mods:install", vec![payload], cx, move |this, r, cx| {
            if let Some(mm) = this.modal.as_mut().filter(|mm| fav_key(&mm.card.cat_id, &mm.card.name) == modal_key) {
                mm.installing = false;
            }
            if let Ok(v) = &r
                && let Some(arr) = v["folded"].as_array()
            {
                let folded: Vec<String> = arr.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
                if let Some(msg) = super::queue::folded_toast_text(&folded) {
                    this.toast(msg, ToastKind::Ok, cx);
                }
            }
            match r {
                Err(e) => this.toast(install_failed(&name, &e), ToastKind::Error, cx),
                Ok(v) if v["already"] == true => {}
                Ok(v) if v["gameOpen"] == true && waits.is_some() => this.queue_after_dota(waits, cx),
                Ok(v) if v["error"].is_string() => {
                    this.toast(install_failed(&name, v["error"].as_str().unwrap_or("")), ToastKind::Error, cx);
                }
                Ok(v) => {
                    let joined = |k: &str| {
                        v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")
                    };
                    let backgrounds = joined("replacedBackgrounds");
                    let replaced = joined("replaced");
                    let stale = joined("staleOff");
                    let fonts = joined("replacedFonts");
                    if !backgrounds.is_empty() {
                        this.toast(L!("{0} установлен — «{1}» выключен: фон меню может быть только один", name, backgrounds), ToastKind::Info, cx);
                    } else if !replaced.is_empty() {
                        this.toast(L!("{0} установлен — «{1}» выключен: курсор в игре может быть только один", name, replaced), ToastKind::Info, cx);
                    } else if !fonts.is_empty() {
                        this.toast(L!("{0} установлен вместо «{1}»: шрифт в игре может быть только один", name, fonts), ToastKind::Info, cx);
                    } else if !stale.is_empty() {
                        this.toast(L!("Выключено: {0}. Игра обновила карту, а этот ландшафт собран под прежнюю: с ним пропадают деревья и может не работать поиск матча.", stale), ToastKind::Info, cx);
                    } else if is_tool {
                        this.toast(L!("{0} готов", name), ToastKind::Ok, cx);
                    } else {
                        this.toast(L!("{0} установлен", name), ToastKind::Ok, cx);
                    }
                    if let Some(set) = v["wornCursor"].as_str() {
                        this.toast(L!("В Доте надет купленный набор курсоров «{0}». Если мода не видно, сними набор в арсенале Доты.", set), ToastKind::Info, cx);
                    }
                    this.refresh_download_counts(cx);
                    // and on the event's road, while it runs
                    this.event_download(&cat_id, group_id.as_deref(), &name, cx);
                }
            }
            this.load_library(cx);
        });
    }

    /// install.ts refreshDownloadCounts: the install shows in the mod's number.
    pub fn refresh_download_counts(&mut self, cx: &mut gpui::Context<Self>) {
        self.call("catalog:downloadCounts", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.downloads = crate::data::Downloads::from(&v);
            }
        });
    }

    /// installPack: the members kept, each put in one after another, one toast at the end.
    fn pack_install_start(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        if !self.settings.dota_path_valid {
            self.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
            return;
        }
        let pack_name = m.card.name.to_string();
        let pack_key = fav_key(&m.card.cat_id, &m.card.name);
        let Some(raw) = self.mod_info.raw.as_ref() else { return };
        let excluded = self.mod_info.pack_excluded.clone();
        let mut run = PackRun { name: pack_name, key: pack_key, left: vec![], ok: 0, skip: 0, fail: 0, reasons: vec![] };
        for name in pack_names(raw) {
            if excluded.contains(&name) {
                continue;
            }
            // lists.ts findModByName: the catalog's mod by name, across categories
            let hit = self.catalog.categories.iter().flat_map(|c| &c.mods).find(|c| c.name.to_lowercase() == name.to_lowercase()).cloned();
            let Some(card) = hit else {
                run.skip += 1;
                continue;
            };
            // install.ts installMany: a mod with styles keeps everything per style
            let style = if card.file.is_none() && !card.styles.is_empty() { 0 } else { usize::MAX };
            let label = if style == usize::MAX { None } else { style_label(&card, style) };
            let file_ref = if style == usize::MAX { card.file.as_deref() } else { card.styles.get(style).and_then(|s| s.file.as_deref()).or(card.file.as_deref()) };
            if target_of(file_ref).is_none() || self.installed_as(&card, label.as_deref()).is_some() {
                run.skip += 1;
                continue;
            }
            run.left.push(PackEntry { card, style });
        }
        if let Some(mm) = self.modal.as_mut() {
            mm.installing = true;
        }
        self.mod_info.pack_run = Some(run);
        self.pack_install_step(cx);
    }

    /// installMany: sequential on purpose, a mod's pak slot depends on what is already there.
    fn pack_install_step(&mut self, cx: &mut gpui::Context<Self>) {
        let entry = match self.mod_info.pack_run.as_mut() {
            Some(run) if !run.left.is_empty() => Some(run.left.remove(0)),
            Some(_) => None,
            None => return,
        };
        let Some(entry) = entry else {
            self.pack_install_done(cx);
            return;
        };
        let payload = install_payload(&entry.card, entry.style);
        // call_raw: already-installed members answer `{ error, already: true }` and count as skipped
        self.call_raw("mods:install", vec![payload], cx, |this, r, cx| {
            if let Some(run) = this.mod_info.pack_run.as_mut() {
                match r {
                    Ok(v) if v["already"] == true => run.skip += 1,
                    Ok(v) if v["error"].is_string() => {
                        run.fail += 1;
                        run.reasons.push(v["error"].as_str().unwrap_or("").to_string());
                    }
                    Ok(_) => run.ok += 1,
                    Err(e) => {
                        run.fail += 1;
                        run.reasons.push(e);
                    }
                }
            }
            this.pack_install_step(cx);
        });
    }

    fn pack_install_done(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(run) = self.mod_info.pack_run.take() else { return };
        if let Some(mm) = self.modal.as_mut().filter(|mm| fav_key(&mm.card.cat_id, &mm.card.name) == run.key) {
            mm.installing = false;
        }
        let name = run.name;
        let fail_part = if run.fail > 0 { L!(", ошибок {0}", run.fail) } else { String::new() };
        let why = if run.fail > 0 { format!(". {}", reasons(&run.reasons)) } else { String::new() };
        self.toast(
            L!("Пак «{0}»: установлено {1}, пропущено {2}{3}{4}", name, run.ok, run.skip, fail_part, why),
            if run.fail > 0 { ToastKind::Info } else { ToastKind::Ok },
            cx,
        );
        self.load_library(cx);
        self.refresh_download_counts(cx);
    }

    /// mod-window.ts uninstall: asked first, then a pack member leaves its pack.
    pub fn remove_open_mod_ask(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        let name = m.card.name.to_string();
        let Some(rec) = self.open_mod_rec() else { return };
        let key = rec.pack.map_or(rec.id.clone(), |(p, _)| format!("{p}/{}", rec.id));
        let d = self.removal_dialog(L!("Удалить «{0}»?", name), &[key], L!("Удалить"), |this, cx| this.remove_open_mod_do(cx));
        self.open_dialog(d, window, cx);
    }

    fn remove_open_mod_do(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(rec) = self.open_mod_rec() else { return };
        let (id, name, pack) = (rec.id, rec.name, rec.pack);
        let (channel, args) = match pack {
            Some((p, _)) => ("packs:removeMember", vec![json!(p), json!(id)]),
            None => ("mods:remove", vec![json!(id)]),
        };
        self.call(channel, args, cx, move |this, r, cx| {
            match r {
                Ok(_) => this.toast(L!("{0} удалён", name), ToastKind::Ok, cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// mod-window.ts enable: the switched-off mod comes back, in its pack when it lies in one.
    pub fn enable_open_mod(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(rec) = self.open_mod_rec() else { return };
        let (id, name, pack) = (rec.id, rec.name, rec.pack);
        let (channel, args) = match pack {
            Some((p, _)) => ("packs:setMemberEnabled", vec![json!(p), json!(id), json!(true)]),
            None => ("mods:setEnabled", vec![json!(id), json!(true)]),
        };
        self.call(channel, args, cx, move |this, r, cx| {
            match r {
                Ok(_) => this.toast(L!("{0} включён", name), ToastKind::Ok, cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// ModActions.tsx runTool / openToolFolder: the tool's own folder, read off the library
    /// record at the press, then the core runs the first exe in it or opens the folder.
    fn tool_call(&mut self, channel: &'static str, cx: &mut gpui::Context<Self>) {
        let Some(rec) = self.open_mod_rec() else { return };
        let id = rec.id.clone();
        self.call("mods:list", vec![], cx, move |this, r, cx| {
            let Ok(v) = r else { return };
            let rel = v["installed"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|m| m["id"].as_str() == Some(id.as_str()))
                .and_then(|m| m["files"].as_array()?.first().cloned())
                .and_then(|f| f["relPath"].as_str().map(str::to_string));
            let Some(rel) = rel else { return };
            this.call(channel, vec![json!(rel)], cx, |this, r, cx| {
                if let Err(e) = r {
                    this.toast(e, ToastKind::Error, cx);
                }
            });
        });
    }

    pub fn run_tool_mod(&mut self, cx: &mut gpui::Context<Self>) {
        self.tool_call("misc:runTool", cx);
    }

    pub fn tool_folder_mod(&mut self, cx: &mut gpui::Context<Self>) {
        self.tool_call("misc:openToolsFolder", cx);
    }

    /// mod-window.ts openLink / openExtraLink: the browser gets the address.
    pub fn open_mod_url(&mut self, url: String, cx: &mut gpui::Context<Self>) {
        self.call("misc:openExternal", vec![json!(url)], cx, |this, r, cx| {
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }

    /// SoundList.tsx load: nothing is downloaded until the player asks.
    pub fn load_mod_sounds(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        let card = m.card.clone();
        let style_ix = m.style;
        let file = target_of(card.styles.get(style_ix).and_then(|s| s.file.as_deref()).or(card.file.as_deref())).map(str::to_string);
        if !sounds_for(&card.cat_id, file.as_deref()) {
            return;
        }
        let Some(file) = file else { return };
        let key = self.mod_info.key.clone();
        let cat = card.cat_id.clone();
        self.mod_info.sounds = Sounds::Wait;
        self.call("catalog:modSounds", vec![json!(cat), json!(file)], cx, move |this, r, cx| {
            if !this.mod_info.current(&key) || this.modal.as_ref().is_none_or(|m| m.style != style_ix) {
                return;
            }
            match r {
                Ok(v) => {
                    let rows = v["sounds"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|s| {
                            Some(SoundRow { path: s["path"].as_str()?.to_string(), game: s["game"] == true, loading: false, info: None })
                        })
                        .collect();
                    this.mod_info.sounds = Sounds::Shown(rows);
                }
                Err(e) => {
                    this.mod_info.sounds = Sounds::Failed(e.clone());
                    this.toast(e, ToastKind::Error, cx);
                }
            }
        });
    }

    /// SoundList.tsx play: the sound fetched out of the mod's file and played; a second press stops it.
    pub fn probe_mod_sound(&mut self, path: String, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.modal.as_ref() else { return };
        let card = m.card.clone();
        let style_ix = m.style;
        let file = target_of(card.styles.get(style_ix).and_then(|s| s.file.as_deref()).or(card.file.as_deref())).map(str::to_string);
        let Some(file) = file else { return };
        // a second click on the sound that plays stops it (SoundList.tsx)
        if crate::sound::playing_tag().as_deref() == Some(path.as_str()) {
            crate::sound::stop();
            cx.notify();
            return;
        }
        let key = self.mod_info.key.clone();
        let cat = card.cat_id.clone();
        if let Sounds::Shown(rows) = &mut self.mod_info.sounds
            && let Some(row) = rows.iter_mut().find(|r| r.path == path)
        {
            row.loading = true;
        }
        let of = path.clone();
        self.call("catalog:modSound", vec![json!(cat), json!(file), json!(path)], cx, move |this, r, cx| {
            if !this.mod_info.current(&key) || this.modal.as_ref().is_none_or(|m| m.style != style_ix) {
                return;
            }
            let info = match r {
                Ok(v) if v["silent"] == true => SoundInfo::Silent,
                Ok(v) => {
                    // the bytes come as base64; the player starts only on this click
                    use base64::Engine;
                    let bytes = v["bytes"]["$b64"].as_str().and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok());
                    match bytes {
                        Some(b) => {
                            let ext = crate::sound::extension_for_mime(v["mime"].as_str().unwrap_or(""));
                            if let Err(e) = crate::sound::play(&of, &b, ext) {
                                this.toast(e, ToastKind::Error, cx);
                            }
                        }
                        None => this.toast(L!("Не удалось достать звуки: {0}", "no data"), ToastKind::Error, cx),
                    }
                    SoundInfo::Ready(v["seconds"].as_f64().unwrap_or(0.))
                }
                Err(e) if e == "ADPCM" => SoundInfo::Failed(L!("этот формат звука здесь не проигрывается")),
                Err(e) => {
                    this.toast(e.clone(), ToastKind::Error, cx);
                    SoundInfo::Failed(e)
                }
            };
            if let Sounds::Shown(rows) = &mut this.mod_info.sounds
                && let Some(row) = rows.iter_mut().find(|r| r.path == of)
            {
                row.loading = false;
                row.info = Some(info);
            }
        });
    }

    /// MenuPanels.tsx onToggle: one thing shown or hidden, the pick kept until Apply.
    pub fn toggle_menu_panel(&mut self, key: String, cx: &mut gpui::Context<Self>) {
        if let Some(p) = self.mod_info.panels.as_mut()
            && !p.hidden.remove(&key)
        {
            p.hidden.insert(key);
        }
        cx.notify();
    }

    /// mod-window.ts applyMenuPanels: the keys switched off go to the game.
    pub fn apply_menu_panels(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(p) = self.mod_info.panels.as_mut() else { return };
        if p.busy {
            return;
        }
        p.busy = true;
        let hidden: Vec<String> = p.hidden.iter().cloned().collect();
        self.call("menupanels:apply", vec![json!(hidden)], cx, |this, r, cx| {
            if let Some(p) = this.mod_info.panels.as_mut() {
                p.busy = false;
            }
            match r {
                Ok(_) => {
                    this.toast(L!("Настройки главного меню применены"), ToastKind::Ok, cx);
                    this.load_library(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    /// PackList.tsx togglePackMember: a member dropped or kept for this install.
    pub fn toggle_pack_member(&mut self, name: String, cx: &mut gpui::Context<Self>) {
        if !self.mod_info.pack_excluded.remove(&name) {
            self.mod_info.pack_excluded.insert(name);
        }
        cx.notify();
    }

    /// mod-window.ts showAuthor: this category narrowed to the author's mods.
    pub fn show_author_mod(&mut self, name: String, cx: &mut gpui::Context<Self>) {
        let cat = self.modal.as_ref().map(|m| m.card.cat_id.clone());
        self.category = cat.clone();
        self.cat.all_recent = false;
        self.cat.author = name;
        self.cat.installed_only = false;
        self.cat.fav_only = false;
        self.cat.tags.clear();
        if cat.as_deref() == Some("heroes") {
            self.cat.hero.clear();
            self.cat.hero_list = true;
        }
        self.search_input.update(cx, |input, cx| input.set_text("", cx));
        self.page = crate::Page::Catalog;
        self.close_mod(cx);
    }

    /// mod-window.ts showInLibrary: to My mods, where the load order is.
    pub fn show_in_library_mod(&mut self, cx: &mut gpui::Context<Self>) {
        self.page = crate::Page::MyMods;
        self.close_mod(cx);
    }
}

/// install.ts doInstall's payload: the look's file and picture, or the mod's own.
/// What to ask before a terrain takes the map file, from `mods:mapsOwner`: nothing when it is free
/// or the app's own.
fn maps_question(maps: &Value) -> Option<String> {
    (maps["present"] == true).then(|| {
        if maps["owner"] == "minify" {
            L!("В папке карт лежит мод Minify. Ландшафт займёт тот же файл и заменит его — Dota читает только один. Продолжить?")
        } else {
            L!("В папке карт уже лежит ландшафт, поставленный не через приложение. Он будет заменён — Dota читает только один файл карт. Продолжить?")
        }
    })
}

/// catalog/download-error.ts: a failure of the way there, which a proxy or a VPN can mend; the
/// others explain themselves.
fn is_network_error(e: &str) -> bool {
    let low = e.to_lowercase();
    ["timeout", "timed out", "etimedout", "dns", "enotfound", "getaddrinfo", "econnreset", "econnrefused", "connection", "socket", "fetch failed"]
        .iter()
        .any(|w| low.contains(w))
}

/// The toast of an install that failed.
pub(super) fn install_failed(name: &str, e: &str) -> String {
    let hint = if is_network_error(e) { format!(" — {}", L!("Возможно, нужно настроить прокси или включить VPN")) } else { String::new() };
    format!("{name}: {e}{hint}")
}

pub(super) fn install_payload(card: &ModCard, style: usize) -> Value {
    let st = if style == usize::MAX { None } else { card.styles.get(style) };
    json!({
        "categoryId": card.cat_id,
        "name": card.name.as_ref(),
        "styleLabel": st.map(|s| s.label.clone()),
        "fileRef": st.and_then(|s| s.file.clone()).or_else(|| card.file.clone()),
        "preview": st.and_then(|s| s.preview_name.clone()).or_else(|| card.preview_name.clone()),
    })
}

/// The catalog's own JSON of one mod, out of `catalog:load` (modsData's three shapes).
fn raw_mod(v: &Value, cat: &str, name: &str) -> Option<Value> {
    let node = &v["mods"]["modsData"][cat];
    let lists: Vec<&Value> = match node {
        Value::Array(_) => vec![node],
        Value::Object(o) => match o.get("groups").and_then(Value::as_array) {
            Some(groups) => groups.iter().filter_map(|g| g.get("mods")).collect(),
            None => o.get("mods").into_iter().collect(),
        },
        _ => vec![],
    };
    lists
        .into_iter()
        .filter_map(|l| l.as_array())
        .flatten()
        .find(|m| m["name"].as_str() == Some(name))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_programs_map_is_asked_about() {
        let of = |v: Value| maps_question(&v);
        assert_eq!(of(json!({ "present": false })), None);
        let minify = of(json!({ "present": true, "owner": "minify" })).unwrap();
        let other = of(json!({ "present": true, "file": "pak01_dir.vpk" })).unwrap();
        assert!(minify.contains("Minify") && !other.contains("Minify"));
    }

    #[test]
    fn a_proxy_is_suggested_for_the_network_only() {
        assert!(is_network_error("Connection reset") && is_network_error("request TIMED OUT"));
        assert!(!is_network_error("HTTP 404") && !is_network_error("нет места на диске"));
        assert_eq!(install_failed("Mod", "HTTP 404"), "Mod: HTTP 404");
    }

    #[test]
    fn reasons_are_said_once_each() {
        assert_eq!(reasons(&["a".into(), "b".into(), "a".into()]), "a (×2); b");
        assert_eq!(reasons(&vec!["x".to_string(); 5]), "x (×5)");
        assert_eq!(reasons(&[]), "");
    }

    #[test]
    fn the_raw_mod_is_found_in_all_three_shapes() {
        let v = json!({ "mods": { "modsData": {
            "flat": [{ "name": "A" }],
            "boxed": { "mods": [{ "name": "B" }] },
            "grouped": { "groups": [{ "mods": [{ "name": "C" }] }] },
        } } });
        assert_eq!(raw_mod(&v, "flat", "A").unwrap()["name"], "A");
        assert_eq!(raw_mod(&v, "boxed", "B").unwrap()["name"], "B");
        assert_eq!(raw_mod(&v, "grouped", "C").unwrap()["name"], "C");
        assert!(raw_mod(&v, "flat", "Z").is_none());
    }
}
