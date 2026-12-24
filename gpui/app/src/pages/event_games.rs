//! The event's list of mini-games (renderer/event/games/games.ts): titles and rules in words. The
//! games themselves, step by step, are event_play.rs's.

use super::event_model::Side;
use super::event_play::{Info, INFOS};
use crate::L;

/// games.ts gamesFor: the games a side plays, its own and everybody's; without a side, only everybody's.
pub fn games_for(side: Option<Side>) -> Vec<&'static Info> {
    // the live window shows them all, for whoever draws them
    INFOS.iter().filter(|g| cfg!(feature = "ui-live") || g.side.is_none() || g.side == side).collect()
}

/// games.ts gameTitle
pub fn game_title(id: &str) -> String {
    match id {
        "catch" => L!("Лови мешком"),
        "snowballs" => L!("Снежки"),
        "packing" => L!("Упаковка"),
        "steal" => L!("Кража"),
        "garland" => L!("Гирлянда"),
        other => other.to_string(),
    }
}

/// games.ts rules
pub fn game_rules(id: &str) -> String {
    match id {
        "catch" => L!("Двигай мышь: мешок ловит снежинки (+1) и конфеты (+3). Уголь отнимает жизнь. Тридцать секунд, три жизни."),
        "snowballs" => L!("Из сугробов выглядывают проказники: попади в них снежком (+2). Попадёшь в подарок — потеряешь жизнь. Тридцать секунд."),
        "packing" => L!("Открывай по два подарка и ищи одинаковые: пара даёт +5. Когда пар не осталось, выдают новую партию. Шестьдесят секунд."),
        "steal" => L!("Хватай подарки с лент: обычный +2, большой +4. Подарок с колокольчиком звенит и отнимает жизнь. Тридцать секунд."),
        "garland" => L!("Запомни порядок вспышек и повтори его: круг даёт +2 за каждую лампочку, с каждым кругом ряд длиннее. Ошибка отнимает жизнь. Шестьдесят секунд."),
        _ => String::new(),
    }
}
