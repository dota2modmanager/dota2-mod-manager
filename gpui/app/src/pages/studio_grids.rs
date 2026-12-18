//! The hero grids window of the Workshop (renderer/studio/GridsModal.tsx, settings/GridBlock.tsx,
//! views/studio-options.ts openGrids): a switch per grid, on when the grid is in the account's
//! file. A switch writes at once, so the state is always the file's.

use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};
use serde_json::{json, Value};

use super::settings::{row, row_first};
use super::widgets::toggle_sw;
use crate::chrome::ToastKind;
use crate::{L, Shell};

#[derive(Default)]
pub struct GridUi {
    pub state: Option<Value>,
    read: bool,
    loading: bool,
    pub busy: bool,
}

/// GridBlock.tsx KINDS: the three grids, in the order the web lists them.
const KINDS: [(&str, &str); 3] = [
    ("winrate", "По проценту побед"),
    ("attribute", "По атрибутам, лучшие первыми"),
    ("popular", "Чаще всего берут"),
];

impl Shell {
    /// GridBlock.tsx flip: the kinds left after this one, written at once (or removed when none).
    fn studio_grid_flip(&mut self, kind: String, on: bool, cx: &mut Context<Self>) {
        if self.studio.grid.busy {
            return;
        }
        let mut kinds: Vec<String> = self.studio.grid.state.as_ref().map(|g| g["kinds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
        if on {
            kinds.retain(|k| *k != kind);
        } else {
            kinds.push(kind);
        }
        self.studio.grid.busy = true;
        let (channel, args) = if kinds.is_empty() { ("grid:remove", vec![]) } else { ("grid:apply", vec![json!(kinds)]) };
        self.call(channel, args, cx, |this, r, cx| this.studio_grid_done(r, cx));
        cx.notify();
    }

    fn studio_grid_all(&mut self, all: bool, cx: &mut Context<Self>) {
        if self.studio.grid.busy {
            return;
        }
        self.studio.grid.busy = true;
        self.call("grid:all", vec![json!(all)], cx, |this, r, cx| this.studio_grid_done(r, cx));
        cx.notify();
    }

    /// GridBlock.tsx: the error is a toast, the state is read again either way.
    fn studio_grid_done(&mut self, r: Result<Value, String>, cx: &mut Context<Self>) {
        self.studio.grid.busy = false;
        if let Err(e) = r {
            self.toast(e, ToastKind::Error, cx);
        }
        self.call("grid:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                this.studio.grid.state = Some(v.clone());
                this.studio.grid_state = Some(v);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// GridsModal: the rows over the page.
    pub fn studio_grids_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.grid.read {
            self.studio.grid.read = true;
            self.studio.grid.loading = true;
            self.call("grid:state", vec![], cx, |this, r, cx| {
                this.studio.grid.loading = false;
                match r {
                    Ok(v) => {
                        this.studio.grid.state = Some(v.clone());
                        this.studio.grid_state = Some(v);
                    }
                    Err(e) => {
                        // fall back to an empty state instead of looping on grid:state
                        this.studio.grid.state = Some(json!({ "account": false, "kinds": [], "statsAt": null, "all": false, "accounts": 0 }));
                        this.toast(e, ToastKind::Error, cx);
                    }
                }
            });
        }
        let Some(g) = self.studio.grid.state.clone() else {
            return div().child(Shell::studio_busy_btn("gridLoading", L!("Собираю…"))).into_any_element();
        };
        let account = g["account"].as_bool().unwrap_or(false);
        let accounts = g["accounts"].as_u64().unwrap_or(0);
        let all = g["all"].as_bool().unwrap_or(false);
        let kinds: Vec<String> = g["kinds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        let busy = self.studio.grid.busy;
        let mut hint = if account {
            L!("Сетки появятся в выборе героя рядом с твоими, твои остаются как были. Цифры берутся с OpenDota по всем рангам за последние дни.")
        } else {
            L!("Не нашёл аккаунт Steam, в который заходила Dota 2.")
        };
        if let Some(at) = g["statsAt"].as_f64().filter(|n| *n > 0.)
            && let Some(date) = crate::data::short_date(at / 1000.)
        {
            hint.push_str(&format!(" {}", L!("Цифры от {0}.", date)));
        }
        let mut body = div().flex().flex_col().child(row_first(L!("Сетки героев"), hint));
        for (kind, label_key) in KINDS {
            let on = kinds.iter().any(|k| k == kind);
            let can = !busy && account;
            let kind = kind.to_string();
            body = body.child(
                row(L!(label_key), "").pl(px(16.)).child(
                    div()
                        .id(SharedString::from(format!("sgrid-{kind}")))
                        .cursor_pointer()
                        .child(toggle_sw(on, false))
                        .when(!can, |d| d.opacity(0.45))
                        .when(can, |d| d.on_click(cx.listener(move |this, _, _, cx| this.studio_grid_flip(kind.clone(), on, cx)))),
                ),
            );
        }
        let can_all = !busy && accounts > 0;
        body = body.child(
            row(L!("Записать во все аккаунты"), L!("Для тех, кто переключает аккаунты Steam: сетки попадут в каждый аккаунт на этом компьютере, где запускали Dota 2 (сейчас таких {0}). Выключишь — останутся только в текущем.", accounts))
                .pl(px(16.))
                .child(
                    div()
                        .id("sgrid-all")
                        .cursor_pointer()
                        .child(toggle_sw(all, false))
                        .when(!can_all, |d| d.opacity(0.45))
                        .when(can_all, |d| d.on_click(cx.listener(move |this, _, _, cx| this.studio_grid_all(!all, cx)))),
                ),
        );
        body.into_any_element()
    }
}
