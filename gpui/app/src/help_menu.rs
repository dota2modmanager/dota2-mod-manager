//! The menu under the question mark of the title bar.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{anchored, div, point, prelude::*, px, AnyElement, Bounds, Context, FontWeight, Pixels, Window};

use crate::feel::Lit;
use crate::icons::icon;
use crate::pages::widgets::shuts_on_scroll;
use crate::theme::*;
use crate::toast_line::{began, BACK, OUT};
use crate::toast_note::{pour, told};
use crate::{motion, Shell, L};

/// Where the menu is on its way out of its button or back into it.
#[derive(Default)]
pub struct HelpWay {
    /// where the button stands
    pub at: Rc<Cell<Bounds<Pixels>>>,
    open: bool,
    since: Option<Instant>,
}

impl HelpWay {
    fn now(&self) -> f32 {
        match self.since {
            None => 0.,
            Some(since) if self.open => motion::part(since, OUT),
            Some(since) => 1. - motion::part(since, BACK),
        }
    }

    /// How far out it is, 0 to 1, now that it is `open` or shut; `None` when it is not there at all.
    /// One turned round on its way goes on from where it is.
    fn out(&mut self, open: bool) -> Option<f32> {
        if open != self.open {
            let at = self.now();
            self.open = open;
            let now = Instant::now();
            self.since = Some(if open { began(at) } else { now.checked_sub(BACK.mul_f32(1. - at)).unwrap_or(now) });
        }
        let out = self.now();
        (open || out > 0.).then_some(out)
    }
}

impl Shell {
    /// The help menu under its button (`.tb-menu`): the wiki and the Discord.
    /// It pours out of the button the way a note does out of the bell, and back into it.
    pub fn help_menu(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.help_open;
        let out = self.help.out(open)?;
        if out < 1. {
            window.request_animation_frame();
        }
        let told = told(out);
        let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
        let item = |id: &'static str, ic: &'static str, label: String, url: String| {
            let out = !url.is_empty();
            div()
                .id(id)
                .w_full()
                .px_3()
                .py_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded(px(RADIUS_XS))
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .cursor_pointer()
                .hover(|s| s.text_color(text())).lit(state_hover(), None)
                .child(icon(ic, 20.).text_color(primary()))
                .child(label)
                .when(out, |d| d.child(div().ml_auto().child(icon("open_in_new", 16.).text_color(faint()))))
                .on_click(cx.listener(move |this, _, window, cx| {
                    // on its way back into the button it is not a menu any more
                    if !std::mem::take(&mut this.help_open) {
                        return;
                    }
                    if url.is_empty() {
                        this.open_report("", window, cx);
                    } else {
                        let _ = crate::backend::open_with_system(&url);
                    }
                    cx.notify();
                }))
        };
        // ui/help.ts: the catalog's own addresses when its news carry them, these otherwise
        let wiki = self.catalog.news_url("wiki").unwrap_or_else(|| format!("https://d2pfxwiki.pages.dev/{}", if ru { "ru/" } else { "en/" }));
        let discord = self.catalog.news_url("discord.").unwrap_or_else(|| "https://discord.gg/PBvG8D9MxT".into());
        let site = if ru { "https://dota2modmanager.com/ru/" } else { "https://dota2modmanager.com/" };
        let at = self.help.at.get();
        let from = (f32::from(at.center().x), f32::from(at.bottom()) - 8.);
        let (fill, rim) = (surface_solid(), border());
        let shade = shadow_of(shadow_ink(0.55 * told), 0., 10., 34.);
        let panel = div()
            .id("helpMenu")
            .relative()
            .min_w(px(176.))
            // as wide as its border would make it
            .p(px(5.))
            .rounded(px(RADIUS_SM))
            .shadow(vec![shade])
            .map(|d| {
                if out < 1. {
                    d.child(pour(out, from, true, fill, rim).absolute().top_0().left_0().size_full())
                } else {
                    d.child(div().absolute().top_0().left_0().size_full().rounded(px(RADIUS_SM)).border_1().border_color(rim).bg(fill))
                }
            })
            .when(open, |d| {
                d.occlude().on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    if this.help_open {
                        this.help_open = false;
                        this.help_shut = Some(Instant::now());
                        cx.notify();
                    }
                }))
                .child(shuts_on_scroll(|this, _| this.help_open = false, cx))
            })
            .child(
                div()
                    .relative()
                    .opacity(told)
                    .child(item("helpReport", "bug_report", L!("Сообщить о проблеме"), String::new()))
                    .child(item("helpWiki", "menu_book", L!("Вики"), wiki))
                    .child(item("helpDiscord", "forum", "Discord".into(), discord))
                    .child(item("helpSite", "public", L!("Сайт программы"), site.into())),
            );
        let under = point(at.left(), at.bottom() + px(4.));
        // not deferred: that would draw it over the window opened from it, while it goes back
        Some(anchored().position(under).snap_to_window_with_margin(px(8.)).child(panel).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_turned_round_on_its_way_goes_on_from_where_it_is() {
        let mut way = HelpWay::default();
        assert_eq!(way.out(false), None);
        assert!(way.out(true).unwrap() < 0.05);
        way.since = Some(began(0.6));
        assert!((way.out(false).unwrap() - 0.6).abs() < 0.05);
        assert!((way.out(true).unwrap() - 0.6).abs() < 0.05);
    }
}
