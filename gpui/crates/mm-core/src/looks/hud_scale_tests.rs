//! The layout the editor writes: a move keeps the flip the game gives the event feed, and other
//! panels are not given one.

use super::*;

/// The body of one panel's rule in the CSS a layout appends (`#id\n{ ... }`).
fn rule_body(css: &str, id: &str) -> String {
    let head = format!("#{id}\n{{");
    let start = css.find(&head).expect("the panel's rule") + head.len();
    let end = css[start..].find('}').expect("the rule's close") + start;
    css[start..end].to_string()
}

/// The transform declaration of one exact selector in the game's minified style (`sel{...}`).
fn transform_of_selector(css: &str, sel: &str) -> String {
    let head = format!("{sel}{{");
    let start = css.find(&head).expect("the selector") + head.len();
    let end = css[start..].find('}').expect("the rule's close") + start;
    let body = &css[start..end];
    let t = body.find("transform:").expect("a transform") + "transform:".len();
    let rest = &body[t..];
    let semi = rest.find(';').unwrap_or(rest.len());
    rest[..semi].trim().to_string()
}

/// Moving the feed even a pixel keeps the game's vertical flip, with the shift after it: Panorama
/// applies the list from left to right, so the move lands in screen space. Without the flip the inner #ToastManager mirror is left
/// uncancelled and the feed draws upside down.
#[test]
fn moving_the_event_feed_keeps_the_games_flip() {
    let css = with_layout("", &json!([{ "id": "combat_events", "y": 1 }]));
    let body = rule_body(&css, "combat_events");
    assert!(body.contains("translateY(1px)"), "the move is written: {body}");
    assert!(body.contains("scaleY(-1)"), "the game's flip survives the move: {body}");
    let line = &body[body.find("transform:").expect("a transform")..];
    assert!(
        line.find("scaleY(-1)").unwrap() < line.find("translateY(1px)").unwrap(),
        "the shift comes after the flip, so +y moves down the screen: {line}"
    );
}

/// A horizontal move keeps the flip too, and the flip is only the feed's: other panels move plainly.
#[test]
fn other_panels_move_without_a_flip() {
    let css = with_layout("", &json!([{ "id": "combat_events", "x": -2 }, { "id": "topbar", "x": 5, "y": -3 }]));
    let feed = rule_body(&css, "combat_events");
    assert!(feed.contains("translateX(-2px)") && feed.contains("scaleY(-1)"), "{feed}");
    let top = rule_body(&css, "topbar");
    assert!(top.contains("translateX(5px) translateY(-3px)"), "{top}");
    assert!(!top.contains("scaleY"), "no flip is added to a panel the game does not flip: {top}");
}

/// Scaling or fading the feed without moving it writes no transform, so the game's own flip stands.
#[test]
fn the_feed_unmoved_keeps_the_games_transform_untouched() {
    let css = with_layout("", &json!([{ "id": "combat_events", "scale": 110, "opacity": 80 }]));
    let body = rule_body(&css, "combat_events");
    assert!(body.contains("ui-scale: 110%"), "{body}");
    assert!(!body.contains("transform:"), "no move, no transform written: {body}");
}

/// On the game's own files: the feed panel is DOTACombatEvents, flipped scaleY(-1) while its
/// #ToastManager flips back, and a move the editor writes keeps a vertical flip on the panel.
/// (hud_reborn.vxml gives that panel id="combat_events".)
#[test]
fn the_games_feed_flip_is_what_a_move_preserves() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
    let data = ix.read("panorama/styles/hud/dota_hud_combat_events.vcss_c").unwrap().unwrap();
    let (_, css) = crate::panorama_files::read_style(&data).unwrap();
    let panel = transform_of_selector(&css, "DOTACombatEvents");
    assert!(panel.contains("scaleY") && panel.contains('-'), "the game flips the feed vertically: {panel}");
    let toast = transform_of_selector(&css, "#ToastManager");
    assert!(toast.contains("scaleY") && toast.contains('-'), "the toast list flips back: {toast}");
    let laid = with_layout("", &json!([{ "id": "combat_events", "y": 1 }]));
    let body = rule_body(&laid, "combat_events");
    assert!(body.contains("scaleY(-1)"), "a move keeps the flip the game has: {body}");
}

/// wash-color multiplies the panel's own colours, so a tint over the green health bar stayed
/// green under white and went dark under blue. The panel is taken to grey first, then washed.
#[test]
fn a_tint_greys_the_panel_before_washing_it() {
    let css = with_layout("", &json!([{ "id": "lower_hud", "tint": "#3080ff" }]));
    let body = rule_body(&css, "lower_hud");
    let grey = body.find("saturation: 0;").expect("the panel goes grey");
    let wash = body.find("wash-color: #3080ff;").expect("the tint is written");
    assert!(grey < wash, "grey first, then the colour: {body}");
    let plain = rule_body(&with_layout("", &json!([{ "id": "lower_hud", "scale": 110 }])), "lower_hud");
    assert!(!plain.contains("saturation"), "no tint leaves the colours alone: {plain}");
}

/// Dota Plus fades its challenge out with a class when there is none: a chosen opacity must not
/// bring the empty panel back.
#[test]
fn a_faded_challenge_stays_hidden_while_there_is_none() {
    let css = with_layout("", &json!([{ "id": "PlusStatus", "opacity": 50 }]));
    assert!(rule_body(&css, "PlusStatus").contains("opacity: 0.5;"), "{css}");
    assert!(rule_body(&css, "PlusStatus.QuestStatusHidden").contains("opacity: 0;"), "{css}");
    let moved = with_layout("", &json!([{ "id": "PlusStatus", "y": 40 }]));
    assert!(!moved.contains("QuestStatusHidden"), "{moved}");
}

/// Every panel the window offers is in the game's own layout under that id.
#[test]
fn every_part_is_a_panel_of_the_games_hud() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
    let data = ix.read("panorama/layout/hud/hud_reborn.vxml_c").unwrap().unwrap();
    let kv = crate::kv3::read(crate::resource::data(&data, "LaCo", 0).unwrap()).unwrap();
    let missing: Vec<_> = PARTS.iter().filter(|id| !kv.strings.iter().any(|s| s == *id)).collect();
    assert!(missing.is_empty(), "not in the game's HUD: {missing:?}");
}
