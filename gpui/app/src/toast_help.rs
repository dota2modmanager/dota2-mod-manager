//! The buttons on a toast (renderer/ui/toast.ts, ui/error-help.ts): an error offers the part of the
//! troubleshooting guide that fits it and the report for the support channel, a warning the one
//! press that fixes it.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::chrome::ToastKind;
use crate::i18n::Lang;
use crate::theme::*;
use crate::{Shell, L};

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    SteamDownloads,
    /// Dota's own properties in Steam, where the Workshop Tools are ticked
    SteamProperties,
    /// the troubleshooting guide at this address
    Help(String),
    /// the diagnostics report saved, then the Discord it goes to
    Report,
    Discord,
    /// words to add to the crash report of this number
    CrashMore(String),
    /// an author's page in the catalog
    Author(String),
    /// 3D opens on a press from now on, wherever it opened by itself
    ButtonFor3d,
}

fn label(act: &Act) -> String {
    match act {
        Act::SteamDownloads => L!("Загрузки Steam"),
        Act::SteamProperties => L!("Открыть в Steam"),
        Act::Help(_) => L!("Что делать?"),
        Act::Report => L!("Отправить отчёт"),
        Act::Discord => "Discord".into(),
        Act::CrashMore(_) => L!("Рассказать подробнее"),
        Act::Author(_) => L!("Открыть"),
        Act::ButtonFor3d => L!("Открывать 3D по кнопке"),
    }
}

/// The guide's sections and the words that point at them, in each language the window speaks: the
/// message arrives already translated.
const SECTIONS: &[(&str, &[&str])] = &[
    ("workshop-tools", &["workshop tools"]),
    ("patch", &["обновлен", "патч", "update", "patch", "更新", "补丁"]),
    ("crash", &["не запуска", "вылета", "crash", "won't start", "will not start", "does not start", "崩溃", "无法启动"]),
    ("conflict", &["конфликт", "перекрыва", "conflict", "covered", "冲突", "覆盖"]),
    ("nothing", &["не видно", "ничего не измен", "nothing changed", "not in the game", "没有变化", "没有生效"]),
];

/// The guide's address for an error; one that names nothing gets the top of it.
fn help_url(message: &str, lang: Lang) -> String {
    let base = format!("https://dota2modmanager.com/{}docs/troubleshooting/", if lang == Lang::Ru { "ru/" } else { "" });
    let low = message.to_lowercase();
    match SECTIONS.iter().find(|(_, words)| words.iter().any(|w| low.contains(w))) {
        Some((anchor, _)) => format!("{base}#{anchor}"),
        None => base,
    }
}

/// What every error offers, and how long it stays for it: the steps of an install are followed in
/// another window, so those are up long enough to read and start on.
pub fn for_error(message: &str, ms: u64) -> (Vec<Act>, u64) {
    let steam = message.to_lowercase().contains("workshop tools");
    let mut acts = vec![Act::Help(help_url(message, crate::i18n::lang())), Act::Report];
    if steam {
        acts.insert(0, Act::SteamProperties);
    }
    (acts, if steam { ms.max(30_000) } else { ms })
}

impl Shell {
    /// feedback.css `.toast-help`: the links under a message.
    pub fn act_links(&self, id: usize, acts: &[Act], cx: &mut Context<Self>) -> Vec<AnyElement> {
        acts
            .iter()
            .enumerate()
            .map(|(i, act)| {
                let act = act.clone();
                div()
                    .id(("toastAct", id * 8 + i))
                    .mt(px(4.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(primary())
                    .hover(|s| s.underline())
                    .child(label(&act))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        // the toast's own click puts it away
                        cx.stop_propagation();
                        this.toast_pressed(act.clone(), window, cx);
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn toast_pressed(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::SteamDownloads => self.call("game:steamDownloads", vec![], cx, |_, _, _| {}),
            Act::SteamProperties => self.call("game:steamProperties", vec![], cx, |_, _, _| {}),
            Act::Help(url) => self.open_external(&url, cx),
            Act::Report => self.report_for_discord(cx),
            Act::Discord => self.open_discord(cx),
            Act::CrashMore(id) => {
                let note = L!("К отчёту о падении #{0}:", id) + " ";
                self.open_report(&note, window, cx);
            }
            Act::Author(name) => self.open_author_page(name, cx),
            Act::ButtonFor3d => self.open_3d_on_a_press(cx),
        }
    }

    /// The report saved and shown in its folder, then the Discord server opened to drop it in.
    fn report_for_discord(&mut self, cx: &mut Context<Self>) {
        self.call("diag:export", vec![], cx, |this, r, cx| match r {
            Ok(v) if v["cancelled"] == true => {}
            Ok(_) => {
                this.open_discord(cx);
                this.toast_for(L!("Отчёт сохранён и открыт в папке. Перетащи файл в канал поддержки в Discord"), ToastKind::Ok, 9000, cx);
            }
            Err(e) => this.toast_with(e, ToastKind::Info, 7000, vec![Act::Discord], cx),
        });
    }

    fn open_discord(&mut self, cx: &mut Context<Self>) {
        let url = self.catalog.news_url("discord.").unwrap_or_else(|| "https://discord.gg/PBvG8D9MxT".into());
        self.open_external(&url, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_leads_to_the_part_of_the_guide_it_names() {
        let at = |m: &str, l: Lang| help_url(m, l);
        assert_eq!(at("Нужны Workshop Tools", Lang::Ru), "https://dota2modmanager.com/ru/docs/troubleshooting/#workshop-tools");
        assert!(at("Dota won't start", Lang::En).ends_with("com/docs/troubleshooting/#crash"));
        assert!(at("文件冲突", Lang::Zh).ends_with("#conflict"));
        assert!(at("ENOENT", Lang::En).ends_with("/troubleshooting/"));
    }

    #[test]
    fn the_workshop_tools_error_opens_steam_and_waits_for_the_reader() {
        let (acts, ms) = for_error("Install the Workshop Tools", 7000);
        assert_eq!((acts[0].clone(), acts.len(), ms), (Act::SteamProperties, 3, 30_000));
        let (acts, ms) = for_error("no room", 7000);
        assert_eq!((acts.len(), ms), (2, 7000));
        assert_eq!(acts[1], Act::Report);
    }
}
