//! What reaches the app from outside its window: a d2mm:// link or a .d2mm file on its own command
//! line, one a second copy hands over (single.rs), and one macOS opens the app with. mm-core's
//! owner_links reads it and answers with the events the web window listened to: `preset-link`,
//! `mod-link` and `match:focus-restart`.

use std::sync::Mutex;

use gpui::Context;
use mm_core::owner_links;
use serde_json::Value;

use crate::backend::Backend;
use crate::chrome::ToastKind;
use crate::data::{CatalogData, ModCard};
use crate::{pages, L, Page, Shell, Status};

struct Inbox {
    backend: Option<Backend>,
    /// command lines that came before the window did
    waiting: Vec<Vec<String>>,
}

static INBOX: Mutex<Inbox> = Mutex::new(Inbox { backend: None, waiting: Vec::new() });

/// Another copy's command line, whenever it comes and on whatever thread.
pub fn arrived(argv: Vec<String>) {
    let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    match inbox.backend.clone() {
        Some(backend) => deliver(backend, argv, true),
        None => inbox.waiting.push(argv),
    }
}

/// What macOS opened the app with. Shaped as a command line, whose first word is the program.
pub fn opened(urls: Vec<String>) {
    for url in urls {
        arrived(vec![String::new(), url]);
    }
}

/// The window is there: this copy's own link, and all that came before.
pub fn attach(backend: &Backend, own: Vec<String>) {
    let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    inbox.backend = Some(backend.clone());
    deliver(backend.clone(), own, false);
    for argv in std::mem::take(&mut inbox.waiting) {
        deliver(backend.clone(), argv, true);
    }
}

/// What the running copy does with a command line.
#[derive(Debug, PartialEq, Eq)]
enum Wish {
    /// the uninstaller waits for the data folder
    Quit,
    Open { show: bool, link: Option<String> },
}

fn wish(argv: &[String], another: bool) -> Wish {
    if another && mm_core::uninstall::is_uninstall_run(argv) {
        return Wish::Quit;
    }
    // Windows starting it at sign-in beside a copy that already runs asks for no window
    Wish::Open { show: another && !mm_core::tray::started_hidden(argv), link: owner_links::first(argv) }
}

fn deliver(backend: Backend, argv: Vec<String>, another: bool) {
    match wish(&argv, another) {
        Wish::Quit => {
            // the program is being removed: a fetched update must not come after it
            crate::update::not_on_quit();
            backend.tell("app.quit");
        }
        Wish::Open { show, link } => {
            if show {
                backend.tell("win.show");
            }
            // the owner may still be starting, and importing a preset reads a file
            if let Some(link) = link {
                let taken = std::thread::Builder::new()
                    .name("link".into())
                    .spawn(move || owner_links::take(&backend.owner(), Some(&link)));
                if let Err(e) = taken {
                    log::warn!("no thread for a link: {e}");
                }
            }
        }
    }
}

/// catalog/lists.ts findLinkedMod: the mod in the category the link names, or wherever it moved to
/// since the link was made.
pub(crate) fn find_linked<'a>(catalog: &'a CatalogData, cat: &str, name: &str, adult: bool) -> Option<&'a ModCard> {
    let want = name.to_lowercase();
    let named = |m: &&ModCard| m.name.to_lowercase() == want;
    catalog
        .category(cat)
        .and_then(|c| c.mods.iter().find(named))
        .or_else(|| catalog.categories.iter().flat_map(|c| &c.mods).find(named).filter(|m| adult || !m.adult()))
}

impl Shell {
    /// views/catalog.ts openModLink: the catalog on the mod's category, its window on top, on the
    /// look the link names. A link that started the app comes before the catalog and waits for it.
    pub fn open_mod_link(&mut self, link: Value, cx: &mut Context<Self>) {
        let (Some(cat), Some(name)) = (link["cat"].as_str(), link["name"].as_str()) else {
            self.toast(L!("Эта ссылка не ведёт на мод"), ToastKind::Info, cx);
            return;
        };
        if !matches!(self.status, Status::Ready { .. }) {
            self.link_waiting = Some(link);
            return;
        }
        let Some(card) = find_linked(&self.catalog, cat, name, self.settings.show_adult).cloned() else {
            self.toast(L!("Мода «{0}» нет в каталоге", name), ToastKind::Info, cx);
            return;
        };
        if let Some(look) = link["style"].as_str().and_then(|s| card.styles.iter().position(|st| st.label == s)) {
            self.cat.picked_styles.insert(pages::fav_key(&card.cat_id, &card.name), look);
        }
        self.go(Page::Catalog, cx);
        self.open_category(Some(card.cat_id.clone()), cx);
        self.open_mod(card, cx);
    }

    /// views/presets.ts handlePresetImport: a preset that came as a link or a file is parked in
    /// Presets, and the window says so there.
    pub fn preset_arrived(&mut self, answer: &Value, cx: &mut Context<Self>) {
        if let Some(e) = answer["error"].as_str() {
            self.toast(e.to_string(), ToastKind::Error, cx);
        } else if let Some(name) = answer["preset"]["name"].as_str() {
            self.toast(L!("Пресет «{0}» добавлен — нажми «Установить»", name), ToastKind::Ok, cx);
            self.load_presets(cx);
            self.go(Page::Presets, cx);
        }
    }

    /// The window to the front, out of the tray too. After the event that asked: the window cannot
    /// be reached while its own view is being updated.
    pub fn come_forward(&mut self, cx: &mut Context<Self>) {
        cx.defer(|cx| {
            if let Some(window) = cx.windows().first() {
                let _ = window.update(cx, |_, window, cx| crate::tray::bring_forward(window, cx));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn argv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn another_copy_shows_the_window_and_its_own_start_does_not() {
        let open = |show, link: Option<&str>| Wish::Open { show, link: link.map(String::from) };
        assert_eq!(wish(&argv(&["app"]), true), open(true, None));
        assert_eq!(wish(&argv(&["app", "d2mm://mod/a/b"]), true), open(true, Some("d2mm://mod/a/b")));
        assert_eq!(wish(&argv(&["app", "--background"]), true), open(false, None));
        assert_eq!(wish(&argv(&["app", "d2mm://mod/a/b"]), false), open(false, Some("d2mm://mod/a/b")));
        assert_eq!(wish(&argv(&["app", "https://example.com"]), true), open(true, None));
    }

    #[test]
    fn the_uninstaller_has_the_running_copy_quit_and_an_update_does_not() {
        assert_eq!(wish(&argv(&["app", "--uninstall"]), true), Wish::Quit);
        assert!(matches!(wish(&argv(&["app", "--uninstall", "--updated"]), true), Wish::Open { .. }));
    }

    #[test]
    fn a_linked_mod_is_found_where_it_is_now() {
        let catalog = crate::data::parse_catalog(&json!({ "mods": { "modsData": {
            "heroes": [{ "name": "Red Axe", "file": "a.vpk" }],
            "hud": [{ "name": "Clean", "file": "b.vpk" }, { "name": "Bare", "file": "c.vpk", "tags": { "adult": true } }],
        } } }));
        let found = |cat: &str, name: &str, adult| find_linked(&catalog, cat, name, adult).map(|m| m.cat_id.clone());
        assert_eq!(found("heroes", "red axe", false).as_deref(), Some("heroes"));
        assert_eq!(found("heroes", "Clean", false).as_deref(), Some("hud"), "moved to another category");
        assert_eq!(found("heroes", "Bare", false), None, "an adult mod is not brought up by a moved link");
        assert_eq!(found("heroes", "Bare", true).as_deref(), Some("hud"));
        assert_eq!(found("heroes", "Nobody", true), None);
    }
}
