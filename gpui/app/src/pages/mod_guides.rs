//! Inline mod guides (renderer/ui/guide.ts, styles/guide.css): how-tos from `guides.json`
//! shown inside the mod window's About section — single-sentence notes inline, multi-step
//! instructions folded behind a header button.

use std::collections::HashMap;
use std::ops::Range;

use gpui::{div, prelude::*, px, rgba, AnyElement, Context, FontStyle, FontWeight, HighlightStyle, InteractiveText, SharedString, StyledText, UnderlineStyle};
use serde_json::Value;

use crate::feel::Lit;
use crate::data::ModCard;
use crate::i18n::{lang, Lang};
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

/// ui/guide.ts TITLE_MAX: longer block titles read as lead sentences inside the guide.
const TITLE_MAX: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuideStep {
    Text(String),
    Note { icon: Option<String>, text: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuideBlock {
    pub title: Option<String>,
    pub icon: Option<String>,
    pub info: Option<String>,
    pub info_bottom: bool,
    pub steps: Vec<GuideStep>,
    pub result: Option<String>,
    pub warning: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanStyle {
    pub code: bool,
    pub highlight: bool,
    pub bold: bool,
    pub italic: bool,
    pub link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichGuide {
    pub text: String,
    pub runs: Vec<(Range<usize>, SpanStyle)>,
    pub links: Vec<(Range<usize>, String)>,
}

/// ui/guide.ts guideIds + constants.ts GUIDE_ALSO (`warning` pulls in `weather`).
pub fn guide_ids(guide_id: Option<&str>, guides: &HashMap<String, Value>) -> Vec<String> {
    let Some(own) = guide_id.filter(|s| !s.is_empty()) else { return vec![] };
    let mut ids = vec![own.to_string()];
    if own == "warning" {
        ids.push("weather".to_string());
    }
    ids.into_iter().filter(|id| guides.contains_key(id)).collect()
}

/// ui/guide.ts blocksOf: pick the language array (en falls back to ru, ru falls back to en).
pub fn parse_blocks(guide: &Value, ui_lang: Lang) -> Vec<GuideBlock> {
    let c = &guide["content"];
    let raw = if ui_lang != Lang::Ru {
        c["en"].as_array().or_else(|| c["ru"].as_array())
    } else {
        c["ru"].as_array().or_else(|| c["en"].as_array())
    };
    let text = |s: &str| crate::catalog_i18n::guide(s, if ui_lang == Lang::Zh { "zh-CN" } else { "en" });
    let str_opt = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(text);
    raw.into_iter()
        .flatten()
        .map(|b| {
            let steps = b["steps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| match s {
                    Value::String(t) => Some(GuideStep::Text(text(t))),
                    Value::Object(o) => {
                        let text = text(o.get("text").and_then(Value::as_str).filter(|t| !t.is_empty())?);
                        let ic = o.get("icon").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string);
                        Some(GuideStep::Note { icon: ic, text })
                    }
                    _ => None,
                })
                .collect();
            GuideBlock {
                title: str_opt(&b["title"]),
                icon: b["icon"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
                info: str_opt(&b["info"]),
                info_bottom: b["infoPosition"].as_str() == Some("bottom"),
                steps,
                result: str_opt(&b["result"]),
                warning: str_opt(&b["warning"]),
            }
        })
        .collect()
}

/// ui/guide.ts heading: single short-titled block lends its heading; longer guides say "Гайд".
pub fn guide_heading(blocks: &[GuideBlock]) -> (String, String, bool) {
    if blocks.len() == 1
        && let Some(title) = blocks[0].title.as_deref()
        && title.chars().count() <= TITLE_MAX
    {
        return (title.to_string(), blocks[0].icon.clone().unwrap_or_else(|| "menu_book".into()), true);
    }
    (L!("Гайд"), "menu_book".into(), false)
}

/// ui/guide.ts isNote: a single block with no numbered steps and no result stays unfolded.
pub fn is_guide_note(blocks: &[GuideBlock]) -> bool {
    if blocks.len() != 1 {
        return false;
    }
    let b = &blocks[0];
    b.result.is_none() && !b.steps.iter().any(|s| matches!(s, GuideStep::Text(_)))
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp + 1..];
        if let Some(semi) = rest.find(';').filter(|&i| i <= 10) {
            let ent = &rest[..semi];
            let decoded = match ent {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" | "#39" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                e if e.starts_with('#') => {
                    let num = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X"))
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| e[1..].parse::<u32>().ok());
                    num.and_then(char::from_u32).map(|c| c.to_string())
                }
                _ => None,
            };
            if let Some(d) = decoded {
                out.push_str(&d);
                rest = &rest[semi + 1..];
                continue;
            }
        }
        out.push('&');
    }
    out.push_str(rest);
    out
}

fn attr_value(attrs: &str, name: &str) -> Option<String> {
    let low = attrs.to_ascii_lowercase();
    let needle = format!("{name}=");
    let mut at = 0;
    while let Some(pos) = low[at..].find(&needle) {
        let start = at + pos;
        let boundary = start == 0 || attrs.as_bytes()[start - 1].is_ascii_whitespace();
        at = start + needle.len();
        if !boundary {
            continue;
        }
        let val = attrs[at..].trim_start();
        if let Some(q) = val.chars().next().filter(|&c| c == '"' || c == '\'') {
            let inner = &val[1..];
            let end = inner.find(q)?;
            return Some(decode_entities(&inner[..end]));
        }
        let end = val.find(|c: char| c.is_ascii_whitespace() || c == '>').unwrap_or(val.len());
        return Some(decode_entities(&val[..end]));
    }
    None
}

/// ui/guide.ts fromCatalogHtml + sanitizeGuideHtml: keep only whitelisted inline formatting and
/// http(s) links, emitting ordered non-overlapping byte ranges for GPUI StyledText/InteractiveText.
pub fn parse_guide_html(html: &str) -> RichGuide {
    let mut text = String::new();
    let mut runs: Vec<(Range<usize>, SpanStyle)> = vec![];
    let mut links: Vec<(Range<usize>, String)> = vec![];

    let mut code_depth = 0usize;
    let mut hl_stack: Vec<bool> = vec![];
    let mut bold_depth = 0usize;
    let mut italic_depth = 0usize;
    let mut link_stack: Vec<Option<String>> = vec![];

    let push_text = |chunk: &str,
                     text: &mut String,
                     runs: &mut Vec<(Range<usize>, SpanStyle)>,
                     links: &mut Vec<(Range<usize>, String)>,
                     code_depth: usize,
                     hl_stack: &[bool],
                     bold_depth: usize,
                     italic_depth: usize,
                     link_stack: &[Option<String>]| {
        if chunk.is_empty() {
            return;
        }
        let start = text.len();
        text.push_str(chunk);
        let end = text.len();
        let active_link = link_stack.iter().rev().find_map(|o| o.clone());
        let style = SpanStyle {
            code: code_depth > 0,
            highlight: hl_stack.iter().any(|&on| on),
            bold: bold_depth > 0,
            italic: italic_depth > 0,
            link: active_link.is_some(),
        };
        if style.code || style.highlight || style.bold || style.italic || style.link {
            runs.push((start..end, style));
        }
        if let Some(url) = active_link {
            links.push((start..end, url));
        }
    };

    let mut rest = html;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            let decoded = decode_entities(rest);
            push_text(&decoded, &mut text, &mut runs, &mut links, code_depth, &hl_stack, bold_depth, italic_depth, &link_stack);
            break;
        };
        if lt > 0 {
            let decoded = decode_entities(&rest[..lt]);
            push_text(&decoded, &mut text, &mut runs, &mut links, code_depth, &hl_stack, bold_depth, italic_depth, &link_stack);
        }
        rest = &rest[lt..];
        if rest.starts_with("<!--") {
            match rest.find("-->") {
                Some(end) => rest = &rest[end + 3..],
                None => break,
            }
            continue;
        }
        let Some(gt) = rest.find('>') else {
            let decoded = decode_entities(rest);
            push_text(&decoded, &mut text, &mut runs, &mut links, code_depth, &hl_stack, bold_depth, italic_depth, &link_stack);
            break;
        };
        let inside = rest[1..gt].trim();
        rest = &rest[gt + 1..];
        let closing = inside.starts_with('/');
        let body = inside.trim_start_matches('/').trim_end_matches('/').trim();
        let split = body.find(|c: char| c.is_ascii_whitespace()).unwrap_or(body.len());
        let tag = body[..split].to_ascii_lowercase();
        let attrs = &body[split..];

        match tag.as_str() {
            "code" | "fcode" => {
                if closing { code_depth = code_depth.saturating_sub(1); } else { code_depth += 1; }
            }
            "span" => {
                if closing {
                    hl_stack.pop();
                } else {
                    let is_tg = attr_value(attrs, "id").is_some_and(|v| v == "tg")
                        || attr_value(attrs, "class").is_some_and(|v| v == "g-hl");
                    hl_stack.push(is_tg);
                }
            }
            "b" | "strong" => {
                if closing { bold_depth = bold_depth.saturating_sub(1); } else { bold_depth += 1; }
            }
            "i" | "em" => {
                if closing { italic_depth = italic_depth.saturating_sub(1); } else { italic_depth += 1; }
            }
            "a" => {
                if closing {
                    link_stack.pop();
                } else {
                    let href = attr_value(attrs, "href").filter(|u| {
                        let l = u.to_ascii_lowercase();
                        l.starts_with("http://") || l.starts_with("https://")
                    });
                    link_stack.push(href);
                }
            }
            "br" if !closing => {
                text.push('\n');
            }
            "p" | "li" if closing && !text.is_empty() && !text.ends_with('\n') => {
                text.push('\n');
            }
            _ => {}
        }
    }

    RichGuide { text, runs, links }
}

fn highlight_of(st: SpanStyle) -> HighlightStyle {
    let mut h = HighlightStyle::default();
    if st.code || st.highlight {
        h.color = Some(primary().into());
        h.background_color = Some(primary_dim().into());
    }
    if st.link {
        h.color = Some(primary().into());
        h.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(primary().into()), wavy: false });
    }
    if st.bold {
        h.font_weight = Some(FontWeight::BOLD);
    }
    if st.italic {
        h.font_style = Some(FontStyle::Italic);
    }
    h
}

impl Shell {
    /// The catalog's HTML drawn as text; `on_link` is what its links do.
    pub(super) fn guide_rich_text(
        &self,
        id: SharedString,
        html: &str,
        cx: &Context<Self>,
        on_link: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let rich = parse_guide_html(html);
        let highlights: Vec<(Range<usize>, HighlightStyle)> = rich.runs.into_iter().map(|(r, st)| (r, highlight_of(st))).collect();
        let styled = StyledText::new(rich.text).with_highlights(highlights);
        if rich.links.is_empty() {
            return styled.into_any_element();
        }
        let ranges: Vec<Range<usize>> = rich.links.iter().map(|(r, _)| r.clone()).collect();
        let urls: Vec<String> = rich.links.into_iter().map(|(_, u)| u).collect();
        let weak = cx.entity().downgrade();
        InteractiveText::new(id, styled)
            .on_click(ranges, move |ix, _, cx| {
                if let Some(url) = urls.get(ix).cloned() {
                    let _ = weak.update(cx, |this, cx| on_link(this, &url, cx));
                }
            })
            .into_any_element()
    }

    fn guide_note_row(&self, id_prefix: &str, ic: Option<&str>, html: &str, kind: u8, in_note: bool, cx: &Context<Self>) -> AnyElement {
        // kind: 0 = plain, 1 = result, 2 = warn; guide.css:73-74 drops extra box on plain note inside .mod-about .guide-note
        let plain_inline = in_note && kind != 2;
        let bg = if kind == 2 {
            Some(rgba(0xfbbf241c))
        } else if plain_inline {
            None
        } else {
            Some(bg_deep())
        };
        let ic_color = match kind {
            2 => warning(),
            1 => installed(),
            _ => faint(),
        };
        div()
            .flex()
            .when(plain_inline, |d| d.items_center())
            .when(!plain_inline, |d| d.items_start())
            .gap_2()
            .when(!plain_inline, |d| d.py(px(8.)).px(px(12.)).rounded(px(RADIUS_XS)))
            .when_some(bg, |d, c| d.bg(c))
            .children(ic.map(|name| {
                div()
                    .flex_none()
                    .rounded(px(RADIUS_XS))
                    .bg(primary_dim())
                    .text_color(ic_color)
                    .child(icon(name, 20.))
            }))
            .child(div().flex_1().min_w_0().child(self.guide_rich_text(SharedString::from(format!("{id_prefix}-t")), html, cx, Self::open_external)))
            .into_any_element()
    }

    fn guide_block_view(&self, id_prefix: &str, b: &GuideBlock, skip_title: bool, in_note: bool, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = vec![];
        if let Some(title) = b.title.as_deref().filter(|_| !skip_title) {
            if title.chars().count() > TITLE_MAX {
                out.push(div().text_color(faint()).child(title.to_string()).into_any_element());
            } else {
                out.push(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(TEXT_SM))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(text())
                        .children(b.icon.as_deref().map(|ic| icon(ic, 18.).flex_none().text_color(primary())))
                        .child(title.to_string())
                        .into_any_element(),
                );
            }
        }
        if let Some(info) = b.info.as_deref().filter(|_| !b.info_bottom) {
            out.push(self.guide_note_row(&format!("{id_prefix}-it"), Some("info"), info, 0, in_note, cx));
        }
        if !b.steps.is_empty() {
            let mut step_no = 0usize;
            for (si, step) in b.steps.iter().enumerate() {
                match step {
                    GuideStep::Text(html) => {
                        step_no += 1;
                        out.push(
                            div()
                                .flex()
                                .items_start()
                                .gap_2()
                                .pl_2()
                                .child(div().flex_none().w(px(18.)).text_color(faint()).child(format!("{step_no}.")))
                                .child(div().flex_1().min_w_0().child(self.guide_rich_text(SharedString::from(format!("{id_prefix}-s{si}")), html, cx, Self::open_external)))
                                .into_any_element(),
                        );
                    }
                    GuideStep::Note { icon: ic, text: html } => {
                        out.push(self.guide_note_row(&format!("{id_prefix}-sn{si}"), ic.as_deref(), html, 0, in_note, cx));
                    }
                }
            }
        }
        if let Some(res) = b.result.as_deref() {
            out.push(self.guide_note_row(&format!("{id_prefix}-res"), Some("check_circle"), res, 1, in_note, cx));
        }
        if let Some(warn) = b.warning.as_deref() {
            out.push(self.guide_note_row(&format!("{id_prefix}-warn"), Some("warning"), warn, 2, in_note, cx));
        }
        if let Some(info) = b.info.as_deref().filter(|_| b.info_bottom) {
            out.push(self.guide_note_row(&format!("{id_prefix}-ib"), Some("info"), info, 0, in_note, cx));
        }
        out
    }

    /// ui/guide.ts modGuidesHtml: every guide attached to `card`, rendered for ModModal's About card.
    pub fn mod_guides_view(&mut self, card: &ModCard, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ids = guide_ids(card.guide_id.as_deref(), &self.catalog.guides);
        if ids.is_empty() {
            return vec![];
        }
        let ui_lang = lang();
        let mut out = vec![];
        for id in ids {
            let Some(guide) = self.catalog.guides.get(&id) else { continue };
            let blocks = parse_blocks(guide, ui_lang);
            if blocks.is_empty() {
                continue;
            }
            let (label, head_icon, own_title) = guide_heading(&blocks);
            let note_form = is_guide_note(&blocks);
            let mut body_items: Vec<AnyElement> = vec![];
            for (bi, b) in blocks.iter().enumerate() {
                body_items.extend(self.guide_block_view(&format!("g-{id}-{bi}"), b, bi == 0 && own_title, note_form, cx));
            }
            if note_form {
                out.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .text_size(px(TEXT_SM))
                        .text_color(muted())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(text())
                                .child(icon(&head_icon, 18.).flex_none().text_color(primary()))
                                .child(label),
                        )
                        .children(body_items)
                        .into_any_element(),
                );
            } else {
                let open = self.mod_info.guides_open.contains(&id);
                let toggle_id = id.clone();
                out.push(
                    div()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .bg(surface())
                        .overflow_hidden()
                        .child(
                            div()
                                .id(SharedString::from(format!("guide-head-{id}")))
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_2()
                                .py(px(8.))
                                .px(px(12.))
                                .rounded(px(RADIUS_SM))
                                .text_size(px(TEXT_SM))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if open { text() } else { muted() })
                                .cursor_pointer()
                                .hover(|s| s.text_color(text())).lit(state_hover(), None)
                                .child(icon(&head_icon, 18.).flex_none().text_color(primary()))
                                .child(div().flex_1().min_w_0().truncate().child(label))
                                .child(super::widgets::chevron(open, 0., 2., 18., if open { text() } else { muted() }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.mod_info.guides_open.remove(&toggle_id) {
                                        this.mod_info.guides_open.insert(toggle_id.clone());
                                    }
                                    cx.notify();
                                })),
                        )
                        .when(open, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .px(px(12.))
                                    .pt(px(8.))
                                    .pb(px(12.))
                                    .text_size(px(TEXT_SM))
                                    .text_color(muted())
                                    .children(body_items),
                            )
                        })
                        .into_any_element(),
                );
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn guide_ids_includes_companion_weather_guide_for_warning() {
        let mut guides = HashMap::new();
        guides.insert("warning".into(), json!({}));
        guides.insert("weather".into(), json!({}));
        assert_eq!(guide_ids(Some("warning"), &guides), vec!["warning", "weather"]);
        assert_eq!(guide_ids(Some("missing"), &guides), Vec::<String>::new());
        assert_eq!(guide_ids(None, &guides), Vec::<String>::new());
    }

    #[test]
    fn note_detection_and_heading_follow_guide_ts() {
        let g = json!({
            "content": {
                "ru": [{ "title": "Короткий совет", "icon": "info", "warning": "Осторожно" }],
                "en": [{ "title": "Short tip", "icon": "info", "warning": "Careful" }]
            }
        });
        let blocks = parse_blocks(&g, Lang::En);
        assert!(is_guide_note(&blocks));
        assert_eq!(guide_heading(&blocks), ("Short tip".into(), "info".into(), true));

        let g2 = json!({ "content": { "ru": [{ "title": "Шаги", "steps": ["Раз", { "icon": "info", "text": "Заметка" }, "Два"] }] } });
        let blocks2 = parse_blocks(&g2, Lang::Ru);
        assert!(!is_guide_note(&blocks2));
        assert_eq!(blocks2[0].steps.len(), 3);
    }

    #[test]
    fn chinese_guides_translate_titles_and_steps_without_rewriting_changed_instructions() {
        let g = json!({ "content": { "en": [{
            "title": "Unpacking VPK",
            "steps": ["Unpack the archive", { "icon": "info", "text": "Run VPKTool: <code>./VPKTool</code>" }],
            "warning": "A changed instruction"
        }] } });
        let blocks = parse_blocks(&g, Lang::Zh);
        assert_eq!(blocks[0].title.as_deref(), Some("解包 VPK"));
        assert_eq!(blocks[0].steps[0], GuideStep::Text("解压下载的压缩包。".into()));
        assert_eq!(blocks[0].steps[1], GuideStep::Note { icon: Some("info".into()), text: "运行 VPKTool：<code>./VPKTool</code>".into() });
        assert_eq!(blocks[0].warning.as_deref(), Some("A changed instruction"));
        assert_eq!(parse_blocks(&g, Lang::En)[0].title.as_deref(), Some("Unpacking VPK"));
    }

    #[test]
    fn html_parser_keeps_whitelisted_markup_and_drops_unsafe_links() {
        let r = parse_guide_html(
            "Open <fcode>gameinfo.gi</fcode> and <span id=\"tg\">check</span> <a href=\"https://example.com/a\">docs</a> <a href=\"javascript:alert(1)\">bad</a><script>x</script>",
        );
        assert_eq!(r.text, "Open gameinfo.gi and check docs badx");
        assert_eq!(r.links.len(), 1);
        assert_eq!(r.links[0].1, "https://example.com/a");
        assert_eq!(&r.text[r.links[0].0.clone()], "docs");
        assert!(r.runs.iter().any(|(rng, st)| st.code && &r.text[rng.clone()] == "gameinfo.gi"));
        assert!(r.runs.iter().any(|(rng, st)| st.highlight && &r.text[rng.clone()] == "check"));
    }
}
