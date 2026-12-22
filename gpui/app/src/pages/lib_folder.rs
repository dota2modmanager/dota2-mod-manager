//! The folder, language, Minify, Steam verify and patch-repair notices over My mods
//! (renderer/library/FolderBanners.tsx, core/minify-notice.ts, views/library/build.ts,
//! library/install-check.ts): pure case selection and words, tested apart from GPUI.

use serde_json::Value;

use crate::dialog::Level;
use crate::i18n::plural;
use crate::L;

/// Which note about Minify fits this machine (core/minify-notice.ts).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MinifyCase {
    Unmountable,
    MinifyLive,
    Shared,
    Unknown,
    OursRead,
    MinifyEmpty,
    Elsewhere,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinifyNotice {
    pub case: MinifyCase,
    pub warn: bool,
    pub folder: String,
    pub mounted: Option<String>,
    pub our_folder: String,
    pub reserved_label: Option<String>,
    pub our_mods: usize,
}

/// Which `-language` case is in Steam's launch options (FolderBanners.tsx LaunchLang).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaunchLangCase {
    English,
    Followed,
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepairTouched {
    pub off: Vec<String>,
    pub carried: Vec<String>,
    pub mods: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepairFacts {
    pub state: String,
    pub steam: Option<String>,
    pub error: Option<String>,
    pub healed: Vec<String>,
    pub touched: Option<RepairTouched>,
    pub while_closed: bool,
}

/// The folder/repair slice of `BannersModel` (views/library/build.ts banners()).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderModel {
    /// the language folder mods go into (`gameLang.folder`)
    pub folder: String,
    /// `(mounted, folder)` when the game mounts another language folder than ours
    pub mounted: Option<(String, String)>,
    /// `(suffix, mod_files)` left in folders the game does not read
    pub stranded: Vec<(String, u64)>,
    /// `(lang, followed)` for `-language` in Steam's launch options
    pub launch_lang: Option<(String, bool)>,
    /// launch options Dota will not search for a match with
    pub no_matchmaking: Vec<String>,
    /// English text with the Russian voice downloaded, before "Понятно"
    pub russian_voice: bool,
    pub minify: Option<MinifyNotice>,
    pub prelaunch: bool,
    /// `(id, name)` of fonts/cursors Steam put back without a cached archive
    pub stuck: Vec<(String, String)>,
    pub repair: RepairFacts,
}

/// The action button a folder banner offers, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderAction {
    MoveFrom(String),
    RussianVoiceSeen,
    ReinstallStuck,
    RepairNow { label: String },
    RepairSeen,
}

/// One folder banner ready to render, in the order `FolderBanners.tsx` draws them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderBanner {
    pub warn: bool,
    pub icon: &'static str,
    pub bold: String,
    /// optional inline code text after `bold`, prefixed with `: ` (repair failed error)
    pub code: Option<String>,
    pub rest: String,
    pub action: Option<FolderAction>,
}

fn str_list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect()
}

/// core/minify-notice.ts `minifyNotice`: decide which Minify case and severity apply.
pub fn minify_notice(m: &Value, our_mods: usize) -> Option<MinifyNotice> {
    if !m["present"].as_bool().unwrap_or(false) {
        return None;
    }
    let mounts = m["mounts"].as_bool().unwrap_or(false);
    let live = m["live"].as_str().unwrap_or("");
    let sharing = m["sharing"].as_bool().unwrap_or(false);
    let mounted = m["mounted"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let folder = m["folder"].as_str().unwrap_or("").to_string();
    let our_folder = m["ourFolder"].as_str().unwrap_or("").to_string();
    let reserved_label = m["reservedLabel"].as_str().filter(|s| !s.is_empty()).map(str::to_string);

    let (warn, case) = if !mounts {
        (false, MinifyCase::Unmountable)
    } else if live == "minify" {
        (true, MinifyCase::MinifyLive)
    } else if live == "both" || sharing {
        (false, MinifyCase::Shared)
    } else if live == "unknown" || mounted.is_none() {
        (false, MinifyCase::Unknown)
    } else if live == "ours" || mounted.as_deref() == Some(our_folder.as_str()) {
        (false, MinifyCase::OursRead)
    } else if mounted.as_deref() == Some(folder.as_str()) {
        (our_mods > 0, MinifyCase::MinifyEmpty)
    } else {
        (true, MinifyCase::Elsewhere)
    };
    Some(MinifyNotice { case, warn, folder, mounted, our_folder, reserved_label, our_mods })
}

/// FolderBanners.tsx `minifyBody`: `(bold, rest)` for a Minify notice.
pub fn minify_words(m: &MinifyNotice) -> (String, String) {
    let one = L!("Dota монтирует ровно одну языковую папку.");
    let mounted = m.mounted.as_deref().unwrap_or("");
    match m.case {
        MinifyCase::Unmountable => (
            L!("Рядом установлен Minify"),
            L!(
                ". Он собирает в dota_{0}, а {1} Папку с таким именем игра не читает — его моды сейчас не грузятся, и на наши это не влияет. В свежих версиях Minify это решено переходом на голландский.",
                m.folder,
                one
            ),
        ),
        MinifyCase::MinifyLive => (
            L!("Игра читает моды Minify из dota_{0}", mounted),
            L!(
                ", а наши {0} лежат в dota_{1} и сейчас не грузятся. {2} Какую именно — решает параметр запуска Dota, и сейчас он указывает на папку Minify.",
                m.our_mods,
                m.our_folder,
                one
            ),
        ),
        MinifyCase::Shared => (
            L!("Minify рядом, и обе программы работают"),
            L!(
                ": моды в одной папке dota_{0}, а слоты {1}, куда он пишет, мы не занимаем.",
                m.folder,
                m.reserved_label.as_deref().unwrap_or("pak65-67")
            ),
        ),
        MinifyCase::OursRead => (
            L!("Рядом установлен Minify"),
            L!(
                ". Игра читает dota_{0}, куда ставятся наши моды. Minify собирает в dota_{1}, поэтому его моды сейчас не грузятся. {2}",
                m.our_folder,
                m.folder,
                one
            ),
        ),
        MinifyCase::MinifyEmpty => (
            L!("Игра читает папку Minify dota_{0}, а она пуста", mounted),
            if m.our_mods > 0 {
                L!(
                    ". Наши {0} лежат в dota_{1} и сейчас не грузятся. {2} Какую читать, решает параметр запуска Dota.",
                    m.our_mods,
                    m.our_folder,
                    one
                )
            } else {
                L!(". Наши моды ставятся в dota_{0}. {1} Какую читать, решает параметр запуска Dota.", m.our_folder, one)
            },
        ),
        MinifyCase::Elsewhere => (
            L!("Игра читает dota_{0}, а там нет ни наших модов, ни модов Minify", mounted),
            L!(". Наши ставятся в dota_{0}, Minify собирает в dota_{1}. {2}", m.our_folder, m.folder, one),
        ),
        MinifyCase::Unknown => (
            L!("Рядом установлен Minify"),
            L!(". Он собирает в dota_{0}, наши моды ставятся в dota_{1}. {2}", m.folder, m.our_folder, one),
        ),
    }
}

/// FolderBanners.tsx `LaunchLang`: classify `-language` in Steam's launch options.
pub fn launch_lang_case(lang: &str, followed: bool) -> LaunchLangCase {
    if lang.eq_ignore_ascii_case("english") && !followed {
        LaunchLangCase::English
    } else if followed {
        LaunchLangCase::Followed
    } else {
        LaunchLangCase::Unknown
    }
}

/// FolderBanners.tsx `LaunchLang`: `(warn, bold, rest)` for `-language`.
pub fn launch_lang_words(lang: &str, followed: bool) -> (bool, String, String) {
    match launch_lang_case(lang, followed) {
        LaunchLangCase::English => (
            true,
            L!("В параметрах запуска Dota стоит -language english"),
            L!(". У английского нет своей папки, с ним Дота не увидит моды. Убери параметр: английские текст и голоса останутся. Steam → Dota 2 → Свойства → Параметры запуска."),
        ),
        LaunchLangCase::Followed => (
            false,
            L!("В параметрах запуска Dota стоит -language {0}", lang),
            L!(", поэтому игра читает папку dota_{0} — туда приложение моды и ставит. Уберёшь параметр, и они переедут обратно сами.", lang),
        ),
        LaunchLangCase::Unknown => (
            true,
            L!("В параметрах запуска Dota стоит -language {0}", lang),
            L!(". Такого языка у Доты нет, папку по нему она не смонтирует, а язык текста он всё равно заберёт. Убери его: Steam → Dota 2 → Свойства → Параметры запуска."),
        ),
    }
}

/// Parse `patch:repairState` or a `"patch-repair"` event payload.
pub fn parse_repair(v: &Value) -> RepairFacts {
    let touched = v["touched"].as_object().map(|_| RepairTouched {
        off: str_list(&v["touched"]["off"]),
        carried: str_list(&v["touched"]["carried"]),
        mods: str_list(&v["touched"]["mods"]),
    });
    RepairFacts {
        state: v["state"].as_str().unwrap_or("idle").to_string(),
        steam: v["steam"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        error: v["error"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        healed: str_list(&v["healed"]),
        touched,
        while_closed: v["whileClosed"] == true,
    }
}

/// FolderBanners.tsx `touchedText`: carried HUDs, switched-off HUDs, and pre-patch marks.
pub fn touched_text(touched: Option<&RepairTouched>) -> String {
    let Some(t) = touched else { return String::new() };
    let mut out = String::new();
    if !t.carried.is_empty() {
        let names = t.carried.iter().map(|n| format!("«{n}»")).collect::<Vec<_>>().join(", ");
        out.push_str(&if t.carried.len() == 1 {
            L!(". Мод {0} перенесён на новый интерфейс игры: разметка теперь игровая, стили и картинки мода на месте", names)
        } else {
            L!(". Моды {0} перенесены на новый интерфейс игры: разметка теперь игровая, стили и картинки модов на месте", names)
        });
    }
    if !t.off.is_empty() {
        let names = t.off.iter().map(|n| format!("«{n}»")).collect::<Vec<_>>().join(", ");
        out.push_str(&if t.off.len() == 1 {
            L!(". Мод {0} выключен: патч поменял интерфейс игры, а мод возвращает прежний, и с ним Dota не запускается. Включи его снова, когда автор обновит мод", names)
        } else {
            L!(". Моды {0} выключены: патч поменял интерфейс игры, а они возвращают прежний, и с ними Dota не запускается. Включи их снова, когда авторы обновят моды", names)
        });
    }
    let mods: Vec<&String> = t.mods.iter().filter(|n| !t.off.contains(n) && !t.carried.contains(n)).collect();
    if !mods.is_empty() {
        let shown = mods.iter().take(3).map(|n| format!("«{n}»")).collect::<Vec<_>>().join(", ");
        let names = if mods.len() > 3 { format!("{shown} {}", L!("и ещё {0}", mods.len() - 3)) } else { shown };
        out.push_str(&if mods.len() == 1 {
            L!(". Патч поменял файлы, которые подменяет мод {0}. Он помечен «до патча»: если в игре что-то выглядит не так, начни с него.", names)
        } else {
            L!(". Патч поменял файлы, которые подменяют моды {0}. Они помечены «до патча»: если в игре что-то выглядит не так, начни с них.", names)
        });
    }
    out
}

/// Build the folder/repair portion of `BannersModel` from `settings:get`, `patch:repairState`
/// and `mods:list`'s `verifyStuck` (views/library/build.ts banners()).
pub fn folder_model(settings: &Value, repair: &Value, stuck: &[(String, String)], our_mods: usize) -> FolderModel {
    let gl = &settings["gameLang"];
    let folder = gl["folder"].as_str().unwrap_or("").to_string();
    let mounted = gl["mounted"]
        .as_str()
        .filter(|m| !m.is_empty() && *m != folder.as_str())
        .map(|m| (m.to_string(), folder.clone()));
    let stranded = gl["stranded"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let suffix = f["suffix"].as_str()?.to_string();
            let count = f["modFiles"].as_u64().unwrap_or(0);
            Some((suffix, count))
        })
        .collect();
    let launch_lang = gl["launchLang"].as_str().filter(|l| !l.is_empty()).map(|lang| {
        let followed = !folder.is_empty() && lang.eq_ignore_ascii_case(&folder);
        (lang.to_string(), followed)
    });
    let no_matchmaking = str_list(&gl["noMatchmaking"]);
    let russian_voice = launch_lang.is_none()
        && folder == "russian"
        && gl["uiLanguage"].as_str() == Some("english")
        && gl["voice"].as_bool().unwrap_or(false)
        && !settings["russianVoiceSeen"].as_bool().unwrap_or(false);
    let m = &settings["minify"];
    FolderModel {
        folder,
        mounted,
        stranded,
        launch_lang,
        no_matchmaking,
        russian_voice,
        minify: minify_notice(m, our_mods),
        prelaunch: m["prelaunch"].as_bool().unwrap_or(false),
        stuck: stuck.to_vec(),
        repair: parse_repair(repair),
    }
}

/// Produce every active folder banner in the exact order `FolderBanners.tsx` renders them.
pub fn folder_banners(m: &FolderModel) -> Vec<FolderBanner> {
    let mut out = vec![];
    if let Some((mounted, folder)) = &m.mounted {
        out.push(FolderBanner {
            warn: true,
            icon: "warning",
            bold: L!("Dota сейчас берёт файлы из папки dota_{0}", mounted),
            code: None,
            rest: L!(", а моды ставятся в dota_{0}. Закрой Dota и перезапусти менеджер — он переключит игру сам.", folder),
            action: None,
        });
    }
    for (suffix, count) in &m.stranded {
        let mods = plural(*count as i64, "мод", "мода", "модов");
        out.push(FolderBanner {
            warn: true,
            icon: "warning",
            bold: L!("В папке dota_{0} лежат {1} {2}", suffix, count, mods),
            code: None,
            rest: L!(", которые игра не видит."),
            action: Some(FolderAction::MoveFrom(suffix.clone())),
        });
    }
    if let Some((lang, followed)) = &m.launch_lang {
        let (warn, bold, rest) = launch_lang_words(lang, *followed);
        out.push(FolderBanner {
            warn,
            icon: if warn { "warning" } else { "info" },
            bold,
            code: None,
            rest,
            action: None,
        });
    }
    if !m.no_matchmaking.is_empty() {
        out.push(FolderBanner {
            warn: true,
            icon: "warning",
            bold: L!("Поиск матча не заработает: в параметрах запуска Dota стоит {0}", m.no_matchmaking.join(", ")),
            code: None,
            rest: L!(". С этим Dota не ищет игру, моды тут ни при чём. Убери: Steam → Dota 2 → Свойства → Параметры запуска. У каждого аккаунта Steam они свои."),
            action: None,
        });
    }
    if m.russian_voice {
        out.push(FolderBanner {
            warn: false,
            icon: "translate",
            bold: L!("Голоса в игре будут русскими"),
            code: None,
            rest: L!(": у Dota скачана русская озвучка. Нужны английские - поставь в Steam английский язык игры: Dota 2 → Свойства → Язык. Моды останутся на месте."),
            action: Some(FolderAction::RussianVoiceSeen),
        });
    }
    if let Some(min) = &m.minify {
        let (bold, rest) = minify_words(min);
        out.push(FolderBanner {
            warn: min.warn,
            icon: if min.warn { "warning" } else { "handshake" },
            bold,
            code: None,
            rest,
            action: None,
        });
    }
    if m.prelaunch {
        out.push(FolderBanner {
            warn: false,
            icon: "info",
            bold: L!("Steam запускает Minify перед Dota"),
            code: None,
            rest: L!(": в параметрах запуска стоит его команда prelaunch. Это его настройка «Run patches upon launch», включённая по умолчанию с версии 1.14rc7 — игра стартует после того, как патч отработает. Если Dota перестала запускаться, выключи эту галочку в настройках Minify."),
            action: None,
        });
    }
    if !m.stuck.is_empty() {
        let names = m.stuck.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ");
        out.push(FolderBanner {
            warn: true,
            icon: "warning",
            bold: L!("Проверка файлов Steam вернула оригиналы игры"),
            code: None,
            rest: L!(": {0}. Архива для установки уже нет — скачать заново?", names),
            action: Some(FolderAction::ReinstallStuck),
        });
    }
    let r = &m.repair;
    match r.state.as_str() {
        "waiting" if r.steam.is_some() => out.push(FolderBanner {
            warn: false,
            icon: "sync",
            bold: if r.steam.as_deref() == Some("validating") {
                L!("Steam проверяет файлы Dota")
            } else {
                L!("Steam обновляет Dota")
            },
            code: None,
            rest: L!(". Проверка и обновление возвращают оригинальные файлы игры. Как только Steam закончит, приложение само вернёт моды. Отменять проверку не нужно."),
            action: None,
        }),
        "waiting" => out.push(FolderBanner {
            warn: true,
            icon: "update",
            bold: L!("Dota обновилась, пока игра запущена"),
            code: None,
            rest: L!(". Моды в этой сессии не работают: файлы игры заняты. Закрой Dota — приложение вернёт всё само."),
            action: Some(FolderAction::RepairNow { label: L!("Я закрыл, повтори") }),
        }),
        "failed" => out.push(FolderBanner {
            warn: true,
            icon: "warning",
            bold: L!("Dota обновилась, вернуть моды не вышло"),
            code: r.error.clone(),
            rest: L!(". Закрой Dota и нажми «Повторить» — почти всегда дело в том, что игра держит файлы."),
            action: Some(FolderAction::RepairNow { label: L!("Повторить") }),
        }),
        "done" => {
            let what = if r.healed.is_empty() { L!(", менять ничего не пришлось") } else { L!(", моды и настройки вернули на место") };
            let touched = touched_text(r.touched.as_ref());
            let tail = if touched.is_empty() { L!(". Можно играть.") } else { touched };
            let closed = if r.while_closed {
                format!(
                    " {}",
                    L!("Обновление пришло, пока приложение было закрыто. Если Dota с тех пор запускалась из Steam с ошибкой, причина в этом, и теперь всё исправлено. После обновлений Доты открывай приложение до игры или запускай её кнопкой «Играть» здесь.")
                )
            } else {
                String::new()
            };
            out.push(FolderBanner {
                warn: false,
                icon: "update",
                bold: L!("Dota обновилась"),
                code: None,
                rest: format!("{what}{tail}{closed}"),
                action: Some(FolderAction::RepairSeen),
            });
        }
        _ => {}
    }
    out
}

/// install-check.ts lines 42-51: the folder and stranded lines of the install check.
pub fn check_folder_lines(m: &FolderModel, fallback_folder: &str) -> Vec<(Level, String)> {
    let mut out = vec![];
    let folder = if m.folder.is_empty() { fallback_folder } else { m.folder.as_str() };
    if let Some((mounted, our)) = &m.mounted {
        out.push((Level::Bad, L!("Игра читает dota_{0}, а моды лежат в dota_{1}", mounted, our)));
    } else if let Some((lang, false)) = &m.launch_lang {
        let line = if lang.eq_ignore_ascii_case("english") {
            L!("В параметрах запуска стоит -language english, с ним Дота не видит моды")
        } else {
            L!("В параметрах запуска стоит -language {0}, такую папку игра не читает", lang)
        };
        out.push((Level::Bad, line));
    } else {
        out.push((Level::Ok, L!("Моды лежат в dota_{0}, и игра читает эту папку", folder)));
    }
    if !m.stranded.is_empty() {
        let total: u64 = m.stranded.iter().map(|(_, n)| *n).sum();
        out.push((Level::Bad, L!("Модов в папках, которые игра не читает: {0}", total)));
    } else {
        out.push((Level::Ok, L!("В других языковых папках модов не осталось")));
    }
    out
}

/// install-check.ts lines 61-68: optional warning/error lines from the folder banners.
pub fn check_no_matchmaking(m: &FolderModel) -> Option<(Level, String)> {
    (!m.no_matchmaking.is_empty()).then(|| (Level::Warn, L!("Поиск матча не заработает: в параметрах запуска Dota стоит {0}", m.no_matchmaking.join(", "))))
}

pub fn check_minify(m: &FolderModel) -> Option<(Level, String)> {
    m.minify.as_ref().is_some_and(|n| n.warn).then(|| (Level::Bad, L!("Minify забрал папку, которую читает игра")))
}

pub fn check_repair(m: &FolderModel) -> Option<(Level, String)> {
    matches!(m.repair.state.as_str(), "waiting" | "failed").then(|| (Level::Bad, L!("Dota обновилась, а вернуть моды пока не вышло")))
}

pub fn check_stuck(m: &FolderModel) -> Option<(Level, String)> {
    (!m.stuck.is_empty()).then(|| {
        let names = m.stuck.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ");
        (Level::Bad, L!("Проверка файлов Steam вернула оригиналы: {0}", names))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_minify_no_notice() {
        assert_eq!(minify_notice(&Value::Null, 4), None);
        assert_eq!(minify_notice(&json!({ "present": false, "mounts": true, "live": "minify" }), 4), None);
    }

    #[test]
    fn minify_covers_every_case_and_severity() {
        // 1. unmountable
        let n = minify_notice(&json!({ "present": true, "mounts": false, "folder": "minify", "ourFolder": "russian" }), 7).unwrap();
        assert_eq!((n.case, n.warn), (MinifyCase::Unmountable, false));
        let (b, r) = minify_words(&n);
        assert!(b.contains("Minify") && r.contains("dota_minify"));

        // 2. minify-live
        let n = minify_notice(&json!({ "present": true, "mounts": true, "live": "minify", "mounted": "dutch", "folder": "dutch", "ourFolder": "russian" }), 5).unwrap();
        assert_eq!((n.case, n.warn), (MinifyCase::MinifyLive, true));
        let (b, r) = minify_words(&n);
        assert!(b.contains("dota_dutch") && r.contains('5') && r.contains("dota_russian"));

        // 3. shared (via live == "both" and via sharing == true)
        let n = minify_notice(&json!({ "present": true, "mounts": true, "live": "both", "sharing": true, "mounted": "dutch", "folder": "dutch", "ourFolder": "dutch", "reservedLabel": "pak65-67" }), 3).unwrap();
        assert_eq!((n.case, n.warn), (MinifyCase::Shared, false));
        let (_, r) = minify_words(&n);
        assert!(r.contains("dota_dutch") && r.contains("pak65-67"));

        let n_share = minify_notice(&json!({ "present": true, "mounts": true, "live": "unknown", "sharing": true, "folder": "dutch", "ourFolder": "dutch" }), 0).unwrap();
        assert_eq!((n_share.case, n_share.warn), (MinifyCase::Shared, false));

        // 4. unknown (live == "unknown" or mounted is null)
        let n = minify_notice(&json!({ "present": true, "mounts": true, "live": "unknown", "mounted": null, "folder": "dutch", "ourFolder": "russian" }), 5).unwrap();
        assert_eq!((n.case, n.warn), (MinifyCase::Unknown, false));
        let (_, r) = minify_words(&n);
        assert!(r.contains("dota_dutch") && r.contains("dota_russian"));

        // 5. ours-read (live == "ours", and live == "neither" when mounted == ourFolder)
        let n = minify_notice(&json!({ "present": true, "mounts": true, "live": "neither", "mounted": "russian", "folder": "dutch", "ourFolder": "russian" }), 0).unwrap();
        assert_eq!((n.case, n.warn), (MinifyCase::OursRead, false));
        let (_, r) = minify_words(&n);
        assert!(r.contains("dota_russian") && r.contains("dota_dutch"));

        let n_ours = minify_notice(&json!({ "present": true, "mounts": true, "live": "ours", "mounted": "russian", "folder": "dutch", "ourFolder": "russian" }), 5).unwrap();
        assert_eq!((n_ours.case, n_ours.warn), (MinifyCase::OursRead, false));

        // 6. minify-empty: warn when we have mods, info when we have none
        let n_warn = minify_notice(&json!({ "present": true, "mounts": true, "live": "neither", "mounted": "dutch", "folder": "dutch", "ourFolder": "russian" }), 3).unwrap();
        assert_eq!((n_warn.case, n_warn.warn), (MinifyCase::MinifyEmpty, true));
        let (b, r) = minify_words(&n_warn);
        assert!(b.contains("dota_dutch") && r.contains('3') && r.contains("dota_russian"));

        let n_info = minify_notice(&json!({ "present": true, "mounts": true, "live": "neither", "mounted": "dutch", "folder": "dutch", "ourFolder": "russian" }), 0).unwrap();
        assert_eq!((n_info.case, n_info.warn), (MinifyCase::MinifyEmpty, false));
        let (_, r_empty) = minify_words(&n_info);
        assert!(r_empty.contains("dota_russian") && r_empty != r);

        // 7. elsewhere
        let n = minify_notice(&json!({ "present": true, "mounts": true, "live": "neither", "mounted": "english", "folder": "dutch", "ourFolder": "russian" }), 5).unwrap();
        assert_eq!((n.case, n.warn), (MinifyCase::Elsewhere, true));
        let (b, r) = minify_words(&n);
        assert!(b.contains("dota_english") && r.contains("dota_russian") && r.contains("dota_dutch"));
    }

    #[test]
    fn launch_lang_english_and_other_cases() {
        assert_eq!(launch_lang_case("english", false), LaunchLangCase::English);
        assert_eq!(launch_lang_case("English", false), LaunchLangCase::English);
        let (warn, bold, rest) = launch_lang_words("English", false);
        assert!(warn);
        assert!(bold.contains("-language english"));
        assert!(rest.contains("Steam"));

        // followed (even case-insensitive) is info, not warn
        assert_eq!(launch_lang_case("russian", true), LaunchLangCase::Followed);
        let (warn, bold, rest) = launch_lang_words("russian", true);
        assert!(!warn);
        assert!(bold.contains("-language russian") && rest.contains("dota_russian"));

        // unknown language is warn
        assert_eq!(launch_lang_case("klingon", false), LaunchLangCase::Unknown);
        let (warn, bold, rest) = launch_lang_words("klingon", false);
        assert!(warn);
        assert!(bold.contains("-language klingon") && rest.contains("Steam"));

        // install check line for -language english
        let m = folder_model(
            &json!({ "gameLang": { "folder": "russian", "mounted": "russian", "launchLang": "English" } }),
            &Value::Null,
            &[],
            2,
        );
        assert_eq!(m.launch_lang, Some(("English".to_string(), false)));
        let lines = check_folder_lines(&m, "russian");
        assert!(matches!(lines[0].0, Level::Bad));
        assert!(lines[0].1.contains("-language english"));
    }

    #[test]
    fn folder_banners_follow_web_order_and_install_check_matches() {
        let settings = json!({
            "gameLang": {
                "folder": "russian",
                "mounted": "dutch",
                "launchLang": "english",
                "stranded": [{ "suffix": "german", "modFiles": 2 }],
                "noMatchmaking": ["-tools", "-insecure"],
                "uiLanguage": "english",
                "voice": true
            },
            "russianVoiceSeen": false,
            "minify": {
                "present": true, "mounts": true, "live": "minify",
                "mounted": "dutch", "folder": "dutch", "ourFolder": "russian",
                "prelaunch": true
            }
        });
        let repair = json!({
            "state": "failed",
            "error": "EBUSY"
        });
        let stuck = vec![("c1".to_string(), "Cursor".to_string())];
        let m = folder_model(&settings, &repair, &stuck, 4);
        // launchLang suppresses russianVoice
        assert!(!m.russian_voice);
        let banners = folder_banners(&m);
        let icons: Vec<&str> = banners.iter().map(|b| b.icon).collect();
        // order: mounted, stranded, launchLang, noMatchmaking, minify(warn), prelaunch, stuck, repair(failed)
        assert_eq!(icons, vec!["warning", "warning", "warning", "warning", "warning", "info", "warning", "warning"]);
        assert_eq!(banners[1].action, Some(FolderAction::MoveFrom("german".into())));
        assert_eq!(banners[6].action, Some(FolderAction::ReinstallStuck));
        assert_eq!(banners[7].code.as_deref(), Some("EBUSY"));
        assert!(matches!(banners[7].action, Some(FolderAction::RepairNow { .. })));

        // install check helpers pick up every cause
        let fl = check_folder_lines(&m, "russian");
        assert!(matches!((fl[0].0, fl[1].0), (Level::Bad, Level::Bad)));
        assert!(fl[0].1.contains("dota_dutch") && fl[0].1.contains("dota_russian"));
        assert!(fl[1].1.contains('2'));
        assert!(matches!(check_no_matchmaking(&m), Some((Level::Warn, _))));
        assert!(matches!(check_minify(&m), Some((Level::Bad, _))));
        assert!(matches!(check_repair(&m), Some((Level::Bad, _))));
        assert!(matches!(check_stuck(&m), Some((Level::Bad, _))));
    }

    #[test]
    fn russian_voice_and_repair_done_touched_cases() {
        let settings = json!({
            "gameLang": { "folder": "russian", "mounted": "russian", "uiLanguage": "english", "voice": true },
            "russianVoiceSeen": false
        });
        let repair = json!({
            "state": "done",
            "healed": ["gameinfo"],
            "whileClosed": true,
            "touched": {
                "carried": ["HudA"],
                "off": ["HudB"],
                "mods": ["HudA", "HudB", "M1", "M2", "M3", "M4"]
            }
        });
        let m = folder_model(&settings, &repair, &[], 1);
        assert!(m.russian_voice);
        let banners = folder_banners(&m);
        assert_eq!(banners.len(), 2);
        assert_eq!(banners[0].icon, "translate");
        assert_eq!(banners[0].action, Some(FolderAction::RussianVoiceSeen));
        assert_eq!(banners[1].icon, "update");
        assert_eq!(banners[1].action, Some(FolderAction::RepairSeen));
        assert!(banners[1].rest.contains("«HudA»") && banners[1].rest.contains("«HudB»") && banners[1].rest.contains("«M1»") && !banners[1].rest.contains("«M4»"));
    }
}
