//! MM_GPUI_SCROLL_TEST=<steps>: the window scrolls by itself, a step every 300 ms after the start
//! settles, so a sandbox run can watch the catalog's grid and the Items cards while they move
//! (issues 1192 and 1197: cards that went missing in the middle of a scroll).

use std::time::Duration;

use gpui::{px, Context, ScrollStrategy};

use crate::Shell;

impl Shell {
    pub fn scroll_test(&mut self, cx: &mut Context<Self>) {
        let Some(steps) = std::env::var("MM_GPUI_SCROLL_TEST").ok().and_then(|s| s.parse::<usize>().ok()) else { return };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(10)).await;
            // MM_GPUI_SCROLL_SLOT=<slot>: the slot of the hero's window to scroll, as its rail opens it
            if let Ok(slot) = std::env::var("MM_GPUI_SCROLL_SLOT").map(|s| s.trim().to_string()).and_then(|s| if s.is_empty() { Err(std::env::VarError::NotPresent) } else { Ok(s) }) {
                // the items are read after the window opens: wait for the slot to be there
                for _ in 0..40 {
                    let opened = this
                        .update(cx, |this, cx| {
                            let at = this.items.as_ref().and_then(|d| d.slots.iter().position(|s| s.slot == slot));
                            if at.is_none() {
                                let names: Vec<_> = this.items.iter().flat_map(|d| d.slots.iter().map(|s| s.slot.clone())).collect();
                                log::info!("scroll test: no slot {slot} yet among {names:?}");
                            }
                            at.map(|i| this.tab(crate::pages::ItemView::Slot(i), cx)).is_some()
                        })
                        .unwrap_or(true);
                    if opened {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
                cx.background_executor().timer(Duration::from_secs(3)).await;
            }
            for step in 1..=steps {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let gone = this
                    .update(cx, |this, cx| {
                        if let Some((_, list)) = &this.cat.list {
                            list.scroll_by(px(420.));
                        }
                        this.items_ui.grid_scroll.scroll_to_item(step * 2, ScrollStrategy::Top);
                        cx.notify();
                    })
                    .is_err();
                if gone {
                    return;
                }
            }
        })
        .detach();
    }
}

impl Shell {
    /// MM_GPUI_PICK=<slot>=<item id>;...: once the items are read, each pick put on as a click on its
    /// card would, one after the other, so a sandbox run can build a look to try in the game.
    pub fn pick_test(&mut self, cx: &mut Context<Self>) {
        let Ok(all) = std::env::var("MM_GPUI_PICK") else { return };
        let picks: Vec<(String, String)> =
            all.split(';').filter_map(|p| p.split_once('=')).map(|(s, i)| (s.trim().to_string(), i.trim().to_string())).collect();
        cx.spawn(async move |this, cx| {
            for _ in 0..60 {
                let ready = this.update(cx, |this, _| this.items.is_some()).unwrap_or(false);
                if ready {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
            for (slot, id) in picks {
                let known = this
                    .update(cx, |this, cx| {
                        let Some(s) = this.items.as_ref().and_then(|d| d.slots.iter().find(|s| s.slot == slot)) else {
                            let near: Vec<_> = this
                                .items
                                .iter()
                                .flat_map(|d| d.slots.iter().map(|s| s.slot.clone()))
                                .filter(|s| s.split(':').nth(1) == slot.split(':').nth(1))
                                .collect();
                            log::warn!("pick test: no slot {slot}; the hero's: {near:?}");
                            return false;
                        };
                        let name = s.options.iter().find(|o| o.id == id).map(|o| o.name.to_string()).unwrap_or_default();
                        log::info!("pick test: {slot} = {id} {name}");
                        this.call("cosmetics:pick", vec![serde_json::json!(slot), serde_json::json!(id), serde_json::json!(name), serde_json::json!("")], cx, |_, r, _| {
                            log::info!("pick test: answer {r:?}");
                        });
                        true
                    })
                    .unwrap_or(false);
                if known {
                    cx.background_executor().timer(Duration::from_secs(8)).await;
                }
            }
            log::info!("pick test: done");
        })
        .detach();
    }
}
