//! What following an author is for (renderer/catalog/follow-news.ts): once a start, after the
//! catalog is in, which mods the people you follow added since the last one, and a way to their page.

use gpui::Context;
use serde_json::{json, Value};

use super::person::same_name;
use crate::chrome::ToastKind;
use crate::data::ModCard;
use crate::toast_help::Act;
use crate::{kept, Shell, L};

/// The new mods of followed authors since `seen` (seconds), newest first, each with its author. The
/// first start only sets the time: nothing is new to a list that was never read.
fn new_from_followed<'a>(mods: impl Iterator<Item = &'a ModCard>, follows: &[&str], seen: f64) -> Vec<(&'a ModCard, &'a str)> {
    if seen <= 0. || follows.is_empty() {
        return vec![];
    }
    let mut out: Vec<(&ModCard, &str)> = mods
        .filter(|m| m.date > seen)
        .filter_map(|m| Some((m, m.authors.iter().find(|a| follows.iter().any(|f| same_name(a, f)))?.as_str())))
        .collect();
    out.sort_by(|a, b| b.0.date.total_cmp(&a.0.date));
    out
}

impl Shell {
    /// Once a start, when `social:state` has answered.
    pub fn tell_follow_news(&mut self, cx: &mut Context<Self>) {
        if self.follow_told || !self.likes.enabled || self.off("follows").is_some() {
            return;
        }
        self.follow_told = true;
        let seen = self.kept.number(kept::FOLLOW_SEEN);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.kept.set(kept::FOLLOW_SEEN, json!(now));
        let follows: Vec<&str> = self.profile.social["follows"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let adult = self.settings.show_adult;
        let mods = self.catalog.categories.iter().flat_map(|c| c.mods.iter()).filter(|m| adult || !m.adult());
        let fresh = new_from_followed(mods, &follows, seen);
        let Some((first, author)) = fresh.first() else { return };
        let author = author.to_string();
        let text = if fresh.len() == 1 {
            L!("Новый мод от {0}: {1}", author, first.name)
        } else {
            L!("Новых модов от тех, на кого ты подписан: {0}", fresh.len())
        };
        self.toast_with(text, ToastKind::Ok, 12_000, vec![Act::Author(author)], cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &'static str, author: &str, date: f64) -> ModCard {
        ModCard { name: name.into(), authors: vec![author.to_string()], date, ..Default::default() }
    }

    #[test]
    fn only_newer_mods_of_followed_authors_newest_first() {
        let mods = [card("old", "Ann", 5.), card("a", "Ann", 20.), card("b", "ann", 30.), card("c", "Bob", 40.)];
        let got = new_from_followed(mods.iter(), &["Ann"], 10.);
        assert_eq!(got.iter().map(|(m, _)| m.name.as_ref()).collect::<Vec<_>>(), ["b", "a"]);
        assert!(new_from_followed(mods.iter(), &["Ann"], 0.).is_empty(), "the first start says nothing");
        assert!(new_from_followed(mods.iter(), &[], 10.).is_empty());
    }
}
