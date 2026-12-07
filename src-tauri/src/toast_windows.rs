//! Match mode's notification on Windows (crates/mm-core/src/owner/owner_match_notify.rs), sent here and
//! not through the notification plugin, which offers neither of the two things it needs.
//!
//! It is a Windows "reminder": Windows turns Do not disturb on by itself while a game runs, and a plain
//! notification then goes to the panel without a banner. A reminder still shows, over borderless and full
//! screen Dota alike, with no setting for the player to change. A reminder stays until dismissed, so the
//! app keeps it and takes it down.
//!
//! The button and a click open d2mm:// links, which Windows hands to the app that is running. It is
//! posted under the app's own identity, which the installer registers: a build run on a machine with no
//! installed copy shows nothing.

use std::sync::Mutex;

use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

/// The one last shown, kept so that it can be taken down.
static SHOWN: Mutex<Option<ToastNotification>> = Mutex::new(None);

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// The reminder: the words, the button that opens `link`, Dismiss in Windows' own word, and `click`, what
/// a click elsewhere on it opens. A reminder without a button is shown as a plain notification.
fn xml(title: &str, body: &str, button: &str, link: &str, click: &str) -> String {
    let (title, body, button, link, click) = (escape(title), escape(body), escape(button), escape(link), escape(click));
    format!(
        r#"<toast scenario="reminder" activationType="protocol" launch="{click}"><visual><binding template="ToastGeneric"><text>{title}</text><text>{body}</text></binding></visual><actions><action activationType="protocol" arguments="{link}" content="{button}"/><action activationType="system" arguments="dismiss" content=""/></actions></toast>"#
    )
}

pub fn show(app_id: &str, title: &str, body: &str, button: &str, link: &str, click: &str) -> windows::core::Result<()> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml(title, body, button, link, click)))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)?;
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(toast);
    Ok(())
}

/// Take down the one last shown. One the player already dismissed is gone, and that is no error.
pub fn hide(app_id: &str) {
    let Some(toast) = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    if let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id)) {
        let _ = notifier.Hide(&toast);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_escaped_and_windows_reads_the_document() {
        let text = xml("Match mode", "Nature's <Prophet>", "Restart & play", "d2mm://a", "d2mm://b");
        assert!(text.contains(r#"launch="d2mm://b""#) && text.contains(r#"arguments="d2mm://a""#));
        assert!(text.contains("Restart &amp; play") && text.contains("&lt;Prophet&gt;"));
        XmlDocument::new().unwrap().LoadXml(&HSTRING::from(text)).unwrap();
    }
}
