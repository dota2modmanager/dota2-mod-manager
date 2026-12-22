//! Match mode's heads-up as a system notification (mm-core's owner_match_notify asks for it): the hero
//! picked in a match has mods that wait for a restart, and Dota is in front of the player.
//!
//! Windows gets a "reminder" of its own (`toast`), because it turns Do not disturb on by itself while a
//! game runs and GPUI's plain notification then goes to the panel without a banner. Elsewhere it is
//! GPUI's. Either way the button and a click come back as d2mm:// links, read by links.rs.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};

/// The window has the keyboard, so the player is looking at it. Kept here because the owner asks from
/// a thread that cannot reach the window.
static IN_FRONT: AtomicBool = AtomicBool::new(false);

/// The window came to the front or left it.
pub fn in_front(on: bool) {
    IN_FRONT.store(on, Ordering::Relaxed);
}

fn text(args: &[Value], i: usize) -> &str {
    args.get(i).and_then(Value::as_str).unwrap_or_default()
}

/// `app.notify`: title, body, the button's words, its link and the click's. Answers whether it was
/// shown: not in front of a player who has the window open, where the match pill says the same.
/// `tell` hands the request to the window's thread.
pub fn show(args: Vec<Value>, tell: impl FnOnce(Vec<Value>)) -> Result<Value, String> {
    if IN_FRONT.load(Ordering::Relaxed) {
        return Ok(json!(false));
    }
    #[cfg(windows)]
    {
        let _ = tell;
        toast::show(text(&args, 0), text(&args, 1), text(&args, 2), text(&args, 3), text(&args, 4)).map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    tell(args);
    Ok(json!(true))
}

/// `app.notifyUpdate`: another body on the one that is up.
pub fn update(args: Vec<Value>, tell: impl FnOnce(Vec<Value>)) -> Result<Value, String> {
    #[cfg(windows)]
    {
        let _ = tell;
        toast::update(text(&args, 0)).map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    tell(args);
    Ok(Value::Null)
}

/// `app.notifyHide`: the one that is up taken down.
pub fn hide(tell: impl FnOnce(Vec<Value>)) -> Result<Value, String> {
    #[cfg(windows)]
    {
        let _ = tell;
        toast::hide();
    }
    #[cfg(not(windows))]
    tell(vec![]);
    Ok(Value::Null)
}

/// Linux and macOS, on the window's thread: GPUI's own notifications.
#[cfg(not(windows))]
pub use desktop::on_event;

// built for the tests everywhere, so that a Windows machine checks it too
#[cfg(any(test, not(windows)))]
#[cfg_attr(windows, allow(dead_code))]
mod desktop {
    use gpui::{App, SystemNotification, SystemNotificationAction};
    use serde_json::Value;

    use super::text;

    /// The heads-up is one notification: shown again under this name, it replaces the one before.
    const TAG: &str = "match-hero";

    /// What the one that is up was asked with, to say it again with another body.
    #[derive(Default)]
    pub struct Up(Option<Vec<Value>>);

    impl Up {
        /// What to post for this request, if anything.
        pub fn post(&mut self, channel: &str, args: Vec<Value>) -> Option<SystemNotification> {
            match channel {
                "app.notify" => self.0 = Some(args),
                "app.notifyUpdate" => *self.0.as_mut()?.get_mut(1)? = args.into_iter().next()?,
                _ => {
                    self.0 = None;
                    return None;
                }
            }
            let up = self.0.as_ref()?;
            let own = |i| text(up, i).to_string().into();
            Some(SystemNotification {
                tag: TAG.into(),
                title: own(0),
                body: own(1),
                actions: vec![SystemNotificationAction { id: own(3), label: own(2) }],
            })
        }

        /// The link an answer opens: the button's for the button, the click's for anything else.
        pub fn link(&self, action: Option<&str>) -> Option<String> {
            let up = self.0.as_ref()?;
            let button = text(up, 3);
            Some(if action == Some(button) { button } else { text(up, 4) }.to_string())
        }
    }

    static UP: std::sync::Mutex<Up> = std::sync::Mutex::new(Up(None));

    fn up() -> std::sync::MutexGuard<'static, Up> {
        UP.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One of the three requests, come to the window's thread.
    pub fn on_event(channel: &str, args: Vec<Value>, cx: &mut App) {
        let post = up().post(channel, args);
        let Some(note) = post else {
            cx.dismiss_system_notification(TAG).detach();
            return;
        };
        // here and not at the start: macOS asks the person about notifications once they are used
        cx.on_system_notification_response(|answer, cx| {
            let link = up().link(answer.action_id.as_deref()).filter(|_| answer.tag == TAG);
            if let Some(link) = link {
                cx.dismiss_system_notification(TAG).detach();
                crate::links::arrived(vec![String::new(), link]);
            }
        });
        cx.show_system_notification(note);
    }
}

/// Windows' reminder, as the 4.x shell sent it. It shows over borderless and full screen Dota alike,
/// with no setting for the player to change, and stays until dismissed, so the app keeps it and takes
/// it down. Its body is bound data: a hero swap renames it where it is, without showing it again.
///
/// It is posted under the app's own identity, which the installer's shortcut registers, and Windows
/// hands its links to the installed copy (single.rs): a copy that was never installed shows nothing.
#[cfg(windows)]
mod toast {
    use std::sync::Mutex;

    use windows::core::{Result, HSTRING};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{NotificationData, ToastNotification, ToastNotificationManager, ToastNotifier};

    /// What `update` finds the notification by.
    const TAG: &str = "match-hero";

    /// The one last shown, kept so that it can be taken down.
    static SHOWN: Mutex<Option<ToastNotification>> = Mutex::new(None);

    fn notifier() -> Result<ToastNotifier> {
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(crate::APP_ID))
    }

    /// The body bound to the notification, which can be given anew.
    fn data(body: &str) -> Result<NotificationData> {
        let data = NotificationData::new()?;
        data.Values()?.Insert(&HSTRING::from("body"), &HSTRING::from(body))?;
        Ok(data)
    }

    fn escape(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
    }

    /// The words, the button that opens `link`, Dismiss in Windows' own word, and `click`, what a click
    /// elsewhere on it opens. A reminder without a button is shown as a plain notification.
    fn xml(title: &str, button: &str, link: &str, click: &str) -> String {
        let (title, button, link, click) = (escape(title), escape(button), escape(link), escape(click));
        format!(
            r#"<toast scenario="reminder" activationType="protocol" launch="{click}"><visual><binding template="ToastGeneric"><text>{title}</text><text>{{body}}</text></binding></visual><actions><action activationType="protocol" arguments="{link}" content="{button}"/><action activationType="system" arguments="dismiss" content=""/></actions></toast>"#
        )
    }

    pub fn show(title: &str, body: &str, button: &str, link: &str, click: &str) -> Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml(title, button, link, click)))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        toast.SetTag(&HSTRING::from(TAG))?;
        toast.SetData(&data(body)?)?;
        notifier()?.Show(&toast)?;
        *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(toast);
        Ok(())
    }

    /// Another body on the one that is up. One the player dismissed stays dismissed, which is no error.
    pub fn update(body: &str) -> Result<()> {
        notifier()?.UpdateWithTag(&data(body)?, &HSTRING::from(TAG))?;
        Ok(())
    }

    /// Take down the one last shown. One the player already dismissed is gone, and that is no error.
    pub fn hide() {
        let Some(toast) = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        if let Ok(notifier) = notifier() {
            let _ = notifier.Hide(&toast);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_words_are_escaped_and_windows_reads_the_document() {
            let text = xml("Nature's <Prophet>", "Restart & play", "d2mm://a", "d2mm://b");
            assert!(text.contains(r#"launch="d2mm://b""#) && text.contains(r#"arguments="d2mm://a""#));
            assert!(text.contains("Restart &amp; play") && text.contains("&lt;Prophet&gt;"));
            assert!(text.contains("<text>{body}</text>"));
            XmlDocument::new().unwrap().LoadXml(&HSTRING::from(text)).unwrap();
        }

        /// Puts a real reminder on the screen for a few seconds, on a machine with an installed copy:
        /// cargo test -p mm-gpui a_reminder_comes -- --ignored
        #[test]
        #[ignore = "shows a notification on this machine's screen"]
        fn a_reminder_comes_up_is_renamed_and_goes() {
            use std::time::Duration;
            let up = || {
                let all = ToastNotificationManager::History().unwrap().GetHistoryWithId(&HSTRING::from(crate::APP_ID)).unwrap();
                (0..all.Size().unwrap()).filter(|i| all.GetAt(*i).unwrap().Tag().unwrap() == TAG).count()
            };
            let wait = |n: usize| (0..30).any(|_| up() == n || { std::thread::sleep(Duration::from_millis(100)); false });
            show("Mod Manager", "1", "OK", "d2mm://show-restart", "d2mm://show-restart").unwrap();
            // Windows has an answer only for an app that has shown one
            assert_eq!(notifier().unwrap().Setting().unwrap().0, 0, "notifications of the app are on");
            assert!(wait(1), "it is up");
            let renamed = notifier().unwrap().UpdateWithTag(&data("2").unwrap(), &HSTRING::from(TAG)).unwrap();
            assert_eq!(renamed.0, 0, "renamed where it is");
            std::thread::sleep(Duration::from_secs(3));
            hide();
            assert!(wait(0), "and gone");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::desktop::Up;
    use super::*;

    fn asked() -> Vec<Value> {
        ["Match", "Axe", "Restart", "d2mm://restart-and-play", "d2mm://show-restart"].map(|s| json!(s)).to_vec()
    }

    #[test]
    fn nothing_is_shown_to_a_player_who_has_the_window_in_front() {
        in_front(true);
        let shown = show(asked(), |_| panic!("not handed on"));
        in_front(false);
        assert_eq!(shown, Ok(json!(false)));
    }

    #[test]
    fn a_hero_swap_says_the_same_with_another_body() {
        let mut up = Up::default();
        let first = up.post("app.notify", asked()).unwrap();
        assert_eq!((&*first.body, &*first.actions[0].label), ("Axe", "Restart"));
        let next = up.post("app.notifyUpdate", vec![json!("Lina")]).unwrap();
        assert_eq!((&*next.title, &*next.body, &next.tag), ("Match", "Lina", &first.tag));
        assert!(up.post("app.notifyHide", vec![]).is_none());
        assert!(up.post("app.notifyUpdate", vec![json!("Axe")]).is_none(), "one that is gone is not brought back");
    }

    #[test]
    fn only_the_button_asks_for_a_restart() {
        let mut up = Up::default();
        assert_eq!(up.link(None), None);
        up.post("app.notify", asked());
        assert_eq!(up.link(Some("d2mm://restart-and-play")).as_deref(), Some("d2mm://restart-and-play"));
        for click in [None, Some("default")] {
            assert_eq!(up.link(click).as_deref(), Some("d2mm://show-restart"));
        }
    }
}
