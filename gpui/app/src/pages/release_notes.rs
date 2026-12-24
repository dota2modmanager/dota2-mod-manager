//! The "What's new" window: a release's section of the changelog by weight. What stands under
//! "Highlights" is cards, the first one the largest; "New" is rows, and "Fixed" is small print in two
//! columns (RELEASING.md, "Writing the changelog"; tools/changelog-format.js holds a release to it).
//! In a section from before 6.1.0 the first of its new things stand in for the highlights.

use gpui::{div, linear_color_stop, linear_gradient, prelude::*, px, relative, AnyElement, Div, FontWeight, HighlightStyle, SharedString, StyledText};

use super::home::plain;
use super::widgets::{band, foot, framed};
use crate::icons::icon;
use crate::theme::*;
use crate::L;

/// How many changes get a card in a section without highlights, the largest included.
const CARDS: usize = 5;

/// A line of the changelog: what stands in bold at its start, and the rest.
#[derive(Debug, PartialEq, Clone, Default)]
pub struct Item {
    pub lead: String,
    pub rest: String,
}

/// What stands under one `###`; the words before the first one have no title.
#[derive(Debug, PartialEq, Clone, Default)]
pub struct Group {
    pub title: String,
    pub words: Vec<String>,
    pub items: Vec<Item>,
}

impl Group {
    fn highlights(&self) -> bool {
        matches!(self.title.as_str(), "Главное" | "Highlights")
    }

    fn fixes(&self) -> bool {
        let t = self.title.to_lowercase();
        t.contains("исправлен") || t.contains("fix")
    }
}

/// One version of the notes; its number only when there are several.
#[derive(Debug, PartialEq, Clone, Default)]
pub struct Release {
    pub version: String,
    pub groups: Vec<Group>,
}

fn item_of(line: &str) -> Item {
    if let Some((lead, rest)) = line.strip_prefix("**").and_then(|l| l.split_once("**")) {
        return Item { lead: plain(lead), rest: plain(rest) };
    }
    Item { lead: String::new(), rest: plain(line) }
}

pub fn releases(notes: &str) -> Vec<Release> {
    enum Open {
        No,
        Item,
        Words,
    }
    let mut out = vec![Release { version: String::new(), groups: vec![Group::default()] }];
    let mut raw: Vec<String> = vec![];
    let mut open = Open::No;
    // an item is wrapped over several lines, so it is read once the next thing starts
    let settle = |out: &mut Vec<Release>, raw: &mut Vec<String>, open: &mut Open| {
        let whole = raw.join(" ");
        raw.clear();
        let group = out.last_mut().and_then(|r| r.groups.last_mut()).expect("a group is always open");
        match open {
            Open::Item => group.items.push(item_of(&whole)),
            Open::Words => group.words.push(plain(&whole)),
            Open::No => {}
        }
        *open = Open::No;
    };
    for line in notes.lines() {
        let said = line.trim();
        if let Some(v) = line.strip_prefix("## ") {
            settle(&mut out, &mut raw, &mut open);
            out.push(Release { version: v.trim().to_string(), groups: vec![Group::default()] });
        } else if let Some(t) = line.strip_prefix("### ") {
            settle(&mut out, &mut raw, &mut open);
            out.last_mut().expect("a release is always open").groups.push(Group { title: plain(t), ..Default::default() });
        } else if let Some(i) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            settle(&mut out, &mut raw, &mut open);
            raw.push(i.trim().to_string());
            open = Open::Item;
        } else if said.is_empty() {
            settle(&mut out, &mut raw, &mut open);
        } else {
            if matches!(open, Open::No) {
                open = Open::Words;
            }
            raw.push(said.to_string());
        }
    }
    settle(&mut out, &mut raw, &mut open);
    for r in &mut out {
        r.groups.retain(|g| !g.items.is_empty() || !g.words.is_empty() || !g.title.is_empty());
    }
    out.retain(|r| !r.groups.is_empty());
    out
}

/// A lead that is a sentence of its own is a title; "**The announcer** sounds" is read in one go.
fn titled(i: &Item) -> bool {
    !i.lead.is_empty() && (i.rest.is_empty() || i.lead.ends_with(['.', '!', '?', '。']))
}

fn flowing(i: &Item) -> StyledText {
    let gap = if i.lead.is_empty() || i.rest.is_empty() || i.rest.starts_with([',', '.', ':', ';']) { "" } else { " " };
    let bold = HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), color: Some(text().into()), ..Default::default() };
    let marks = if i.lead.is_empty() { vec![] } else { vec![(0..i.lead.len(), bold)] };
    StyledText::new(format!("{}{gap}{}", i.lead, i.rest)).with_highlights(marks)
}

fn title_of(i: &Item) -> String {
    i.lead.trim_end_matches(['.', '。']).to_string()
}

/// The first change, across the whole window.
fn largest(i: &Item) -> Div {
    let card = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(22.))
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(alpha(primary(), 0.45))
        .bg(linear_gradient(110., linear_color_stop(alpha(primary(), 0.22), 0.), linear_color_stop(alpha(accent(), 0.07), 1.)));
    if !titled(i) {
        return card.child(div().text_size(px(TEXT_MD)).text_color(muted()).child(flowing(i)));
    }
    card.child(div().font_family(HEAD).text_size(px(TEXT_XL)).line_height(relative(1.2)).font_weight(FontWeight::EXTRA_BOLD).child(title_of(i)))
        .child(div().text_size(px(TEXT_BASE)).text_color(muted()).child(i.rest.clone()))
}

fn card(i: &Item) -> Div {
    let card = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(18.))
        .py(px(16.))
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(border())
        .bg(surface());
    if !titled(i) {
        return card.child(div().text_size(px(14.)).text_color(muted()).child(flowing(i)));
    }
    card.child(div().font_family(HEAD).text_size(px(TEXT_MD)).line_height(relative(1.3)).font_weight(FontWeight::BOLD).child(title_of(i)))
        .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(i.rest.clone()))
}

/// Two columns of about the same height, read down and then across.
fn columns(items: &[Item], row: impl Fn(&Item) -> Div, gap: f32) -> Div {
    let long = |i: &Item| i.lead.chars().count() + i.rest.chars().count() + 30;
    let whole: usize = items.iter().map(long).sum();
    let mut at = 0;
    let mut half = 0;
    while at < items.len() && half * 2 < whole {
        half += long(&items[at]);
        at += 1;
    }
    let column = |part: &[Item]| div().flex_1().min_w_0().flex().flex_col().gap(px(gap)).children(part.iter().map(&row));
    div().flex().gap(px(28.)).child(column(&items[..at])).child(column(&items[at..]))
}

fn heading(title: &str, ic: &str, colour: gpui::Rgba, count: usize) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(icon(ic, 20.).text_color(colour))
        .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(title.to_string()))
        .when(count > 0, |d| {
            d.child(div().px(px(8.)).rounded_full().bg(alpha(colour, 0.14)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(colour).child(count.to_string()))
        })
        .child(div().flex_1().h(px(1.)).bg(border()))
}

fn group(g: &Group, cards: usize, newest: bool) -> Div {
    let fixes = g.fixes();
    let mut d = div().flex().flex_col().gap(px(12.));
    if !g.title.is_empty() {
        let (ic, colour) = match () {
            _ if g.highlights() => ("star", primary()),
            _ if fixes => ("build", success()),
            _ => ("auto_awesome", primary()),
        };
        d = d.child(heading(&g.title, ic, colour, g.items.len()));
    }
    d = d.children(g.words.iter().map(|w| div().text_size(px(14.)).text_color(muted()).child(w.clone())));
    if fixes || g.title.is_empty() {
        let row = |i: &Item| {
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .text_size(px(TEXT_SM))
                .text_color(muted())
                .child(div().flex_none().mt(px(7.)).size(px(5.)).rounded_full().bg(alpha(if fixes { success() } else { primary() }, 0.75)))
                .child(div().flex_1().min_w_0().child(flowing(i)))
        };
        return d.child(columns(&g.items, row, 9.));
    }
    let (mut big, rest) = g.items.split_at(cards.min(g.items.len()));
    if let Some((first, others)) = big.split_first().filter(|_| newest) {
        d = d.child(largest(first));
        big = others;
    }
    if !big.is_empty() {
        d = d.children(big.chunks(2).map(|pair| div().flex().gap(px(12.)).children(pair.iter().map(card))));
    }
    let row = |i: &Item| {
        let d = div().pl(px(14.)).border_l_2().border_color(alpha(primary(), 0.4)).text_size(px(TEXT_SM)).text_color(muted());
        if titled(i) {
            d.child(div().text_size(px(TEXT_BASE)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(title_of(i))).child(div().child(i.rest.clone()))
        } else {
            d.child(flowing(i))
        }
    };
    d.when(!rest.is_empty(), |d| d.child(div().pt(px(6.)).child(columns(rest, row, 14.))))
}

/// How many of each group's items are cards: the highlights, or the first new things of the newest
/// release when it has none.
fn cards_of(r: &Release, newest: bool) -> Vec<usize> {
    let marked = r.groups.iter().any(Group::highlights);
    let mut left = if newest && !marked { CARDS } else { 0 };
    r.groups
        .iter()
        .map(|g| match () {
            _ if g.highlights() => g.items.len(),
            _ if g.fixes() || g.title.is_empty() => 0,
            _ => std::mem::take(&mut left).min(g.items.len()),
        })
        .collect()
}

/// The window's head: the version large, and once more behind it, faint.
fn head(version: &str) -> Div {
    let title = if version.is_empty() { L!("Что нового") } else { L!("Что нового в {0}", version) };
    let ghost = div().right(px(18.)).top(px(-34.)).font_family(HEAD).font_weight(FontWeight::EXTRA_BOLD).text_size(px(150.)).line_height(relative(1.2)).child(version.to_string());
    band(ghost, "auto_awesome", L!("Приложение обновилось"), title)
}

pub fn notes_box(version: &str, releases: &[Release], actions: Div) -> AnyElement {
    let several = releases.len() > 1;
    let list = releases.iter().enumerate().map(|(n, r)| {
        div()
            .flex()
            .flex_col()
            .gap(px(26.))
            .when(several && !r.version.is_empty(), |d| {
                d.child(div().font_family(HEAD).text_size(px(TEXT_XL)).font_weight(FontWeight::EXTRA_BOLD).text_color(if n == 0 { text() } else { muted() }).child(SharedString::from(r.version.clone())))
            })
            .children(cards_of(r, n == 0).into_iter().zip(&r.groups).map(|(cards, g)| group(g, cards, n == 0)))
    });
    framed(
        "dialogBox",
        900.,
        vec![
            head(version).into_any_element(),
            div().id("notesBody").min_h_0().overflow_y_scroll().px(px(30.)).py(px(24.)).flex().flex_col().gap(px(34.)).children(list).into_any_element(),
            foot(vec![actions.into_any_element()]).into_any_element(),
        ],
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(lead: &str, rest: &str) -> Item {
        Item { lead: lead.into(), rest: rest.into() }
    }

    #[test]
    fn the_notes_keep_their_versions_headings_and_bold() {
        let one = releases("Words\nof it.\n\n### New\n\n- **One.** Its\n  [end](http://x).\n- Two\n\n### Fixed\n- **The three** works");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].groups[0].words, vec!["Words of it."]);
        assert_eq!(one[0].groups[1], Group { title: "New".into(), words: vec![], items: vec![item("One.", "Its end."), item("", "Two")] });
        assert!(one[0].groups[2].fixes());
        assert!(titled(&one[0].groups[1].items[0]) && !titled(&one[0].groups[2].items[0]));
        let two = releases("## 6.1.1\n\n- a\n\n## 6.1.0\n\n- b");
        assert_eq!(two.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), vec!["6.1.1", "6.1.0"]);
        assert!(releases("").is_empty());
    }

    #[test]
    fn the_highlights_are_the_cards_and_an_older_section_has_its_first_changes_for_them() {
        let marked = &releases("### Highlights\n- **A.** a\n- **B.** b\n\n### New\n- **C.** c\n\n### Fixed\n- **D** d")[0];
        assert_eq!(cards_of(marked, true), vec![2, 0, 0]);
        let older = &releases("### New\n- a\n- b\n\n### Map\n- c\n\n### Fixed\n- d")[0];
        assert_eq!(cards_of(older, true), vec![2, 0, 0]);
        assert_eq!(cards_of(older, false), vec![0, 0, 0]);
    }
}
