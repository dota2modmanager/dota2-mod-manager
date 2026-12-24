//! The small note over the status bar with what asks for something: an error, a message with buttons.
//! It pours out of the bell the way a window comes out of the dock on a Mac: its top rises and
//! widens while its foot is still in the bell, then the foot lets go and the note settles in its
//! place. It goes back into the bell the same way, on the clock of toast_line.rs.

use gpui::{canvas, div, Div, point, prelude::*, px, AnyElement, Bounds, Context, PathBuilder, Pixels};

use crate::chrome::asks;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::theme::*;
use crate::toast_line::at;
use crate::{motion, Shell, Toast, L};

const CORNER: f32 = RADIUS_SM;
/// Half the width of the neck in the bell.
const NECK: f32 = 4.;

fn part(at: f32, from: f32, to: f32) -> f32 {
    ((at - from) / (to - from)).clamp(0., 1.)
}

/// The sides of the note, `at` of the way out of the bell at `bell`: rows of y, left and right from
/// the top down. `card` is its place: left, top, right, bottom.
fn sides(at: f32, bell: (f32, f32), card: [f32; 4]) -> Vec<[f32; 3]> {
    let [left, top, right, bottom] = card;
    let (bx, by) = bell;
    let go = |from: f32, to: f32| motion::ease_in_out(part(at, from, to));
    // it stretches a little past its place, and settles
    let swing = 7. * (std::f32::consts::PI * part(at, 0.45, 1.)).sin();
    let t = by + (top - by) * go(0., 0.62) - swing;
    let b = by + (bottom - by) * go(0.32, 0.9);
    let straight = go(0.4, 0.92);
    // a drop first, as wide as it is tall, and the whole width as it lands
    let drop = (by - t).max(0.) * 0.9;
    let right = (bx + drop).min(right) + (right - (bx + drop).min(right)) * go(0.22, 0.88);
    let left = left.max(bx - NECK - drop * 0.5);
    let at_row = |y: f32| {
        // the neck is the lower part of it, the rest is the body
        let up = ((by - y) / ((by - t) * 0.72).max(1.)).clamp(0., 1.);
        let wide = up * up * (3. - 2. * up);
        let wide = wide + (1. - wide) * straight;
        (bx - NECK + (left - bx + NECK) * wide, bx + NECK + (right - bx - NECK) * wide)
    };
    let tall = (b - t).max(0.);
    let corner = (CORNER + 22. * (1. - go(0.45, 0.95))).min(tall / 2.).min((right - left) / 2.);
    let mut depths: Vec<f32> = (0..=8).map(|i| corner * (1. - (i as f32 / 8. * std::f32::consts::FRAC_PI_2).cos())).collect();
    depths.extend((1..24).map(|i| corner + (tall - 2. * corner) * i as f32 / 24.));
    depths.extend((0..=8).rev().map(|i| tall - corner * (1. - (i as f32 / 8. * std::f32::consts::FRAC_PI_2).cos())));
    depths
        .into_iter()
        .map(|d| {
            let (l, r) = at_row(t + d);
            let round = corner.min((r - l) / 2.);
            let off = d.min(tall - d).max(0.);
            let cut = if off < round { round - (round * round - (round - off) * (round - off)).max(0.).sqrt() } else { 0. };
            [t + d, l + cut, r - cut]
        })
        .collect()
}

fn outline(mut path: PathBuilder, rows: &[[f32; 3]]) -> Option<gpui::Path> {
    let right = rows.iter().map(|r| point(px(r[2]), px(r[0])));
    let left = rows.iter().rev().map(|r| point(px(r[1]), px(r[0])));
    path.add_polygon(&right.chain(left).collect::<Vec<_>>(), true);
    path.build().ok()
}

/// The box it is drawn in, `out` of the way from `from`, a point under it, or over it when it comes
/// `down`.
pub fn pour(out: f32, from: (f32, f32), down: bool, fill: gpui::Rgba, rim: gpui::Rgba) -> impl Styled + IntoElement {
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, _, window, _| {
            let half = 0.5;
            let card = [f32::from(b.left()) + half, f32::from(b.top()) + half, f32::from(b.right()) - half, f32::from(b.bottom()) - half];
            let rows = if down {
                // the same, seen in a mirror under it
                let mut rows = sides(out, (from.0, -from.1), [card[0], -card[3], card[2], -card[1]]);
                rows.iter_mut().for_each(|r| r[0] = -r[0]);
                rows
            } else {
                sides(out, from, card)
            };
            let seen = part(out, 0., 0.08);
            if let Some(path) = outline(PathBuilder::fill(), &rows) {
                window.paint_path(path, alpha(fill, seen));
            }
            if let Some(path) = outline(PathBuilder::stroke(px(1.)), &rows) {
                window.paint_path(path, alpha(rim, seen));
            }
        },
    )
}

/// How much of the words shows: letters cannot be bent, so they come once the box has its shape.
pub fn told(out: f32) -> f32 {
    motion::ease_out(part(out, 0.7, 1.))
}

/// The fill and the rim of a note, and of the help menu, which comes out the same way.
pub fn note_look() -> (gpui::Rgba, gpui::Rgba) {
    (alpha(surface_solid(), 0.86), border())
}

impl Shell {
    /// What a message says, `told` of it showing: its icon, its words, its links, and a cross on
    /// one that asks for something.
    pub fn toast_body(&self, t: &Toast, told: f32, cx: &mut Context<Self>) -> Div {
        let id = t.id;
        // the words of a message that took another's place rise into the box that stays
        let fresh = motion::ease_out(motion::part(t.said, motion::FADE)).min(told);
        let (ic, colour) = crate::toast_log::look(t.kind);
        let words = div().relative().top(px(9. * (1. - fresh))).opacity(fresh).child(t.text.clone()).when(t.more > 0, |d| {
            d.child(div().text_color(faint()).child(L!("и ещё {0}", t.more)))
        });
        div()
            .relative()
            .flex()
            .items_start()
            .gap(px(9.))
            .px(px(13.))
            .py(px(11.))
            .opacity(told)
            .child(icon(ic, 17.).text_color(colour).flex_none().opacity(0.3 + 0.7 * fresh))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(words)
                    .when(!t.acts.is_empty(), |d| d.child(div().flex().flex_wrap().gap_x(px(16.)).children(self.act_links(t.id, &t.acts, cx)))),
            )
            .when(asks(t.kind, &t.acts), |d| {
                d.child(
                    div()
                        .id(("toastClose", id))
                        .flex_none()
                        .text_color(faint())
                        .cursor_pointer()
                        .hover(|s| s.text_color(text()))
                        .child(icon("close", 15.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toast_leave(id, cx);
                        })),
                )
            })
    }

    /// `above` is how far over the foot of the window it stands.
    pub fn toast_note(&self, t: &Toast, above: f32, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let out = at(t);
        let bell = self.bell_at.get();
        let bell = (f32::from(bell.center().x), f32::from(bell.top()) + 8.);
        let told = told(out);
        let (fill, rim) = note_look();
        let shape = pour(out, bell, false, fill, rim);
        div()
            .id(("toast", id))
            .named(|| Mark::new("toast").text(t.text.to_string()).over())
            .absolute()
            // what is under it gets neither its clicks nor the pointer
            .occlude()
            .left(px(10.))
            .bottom(px(above))
            .w(px(340.))
            .text_size(px(13.))
            .line_height(gpui::relative(1.4))
            .text_color(text())
            .cursor_pointer()
            .rounded(px(CORNER))
            .map(|d| {
                if out < 1. {
                    d.child(shape.absolute().top_0().left_0().size_full())
                } else {
                    d.child(div().absolute().top_0().left_0().size_full().rounded(px(CORNER)).border_1().border_color(rim).bg(fill))
                }
            })
            .when(asks(t.kind, &t.acts), |d| {
                let tall = self.note_tall.clone();
                d.child(canvas(move |b, _, _| tall.set(b.size.height.into()), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            })
            .child(self.toast_body(t, told, cx))
            // a button must not vanish under the click: it stays while the pointer is on it
            .on_hover(cx.listener(move |this, on: &bool, _, cx| this.toast_held(id, *on, cx)))
            // the whole of it, and what came before (toast_log.rs)
            .on_click(cx.listener(|this, _, _, cx| this.open_toast_log(cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_pours_out_of_the_bell_and_ends_in_its_place() {
        let (bell, card) = ((27., 780.), [10., 660., 350., 750.]);
        let foot = |at: f32| *sides(at, bell, card).last().unwrap();
        let widest = |at: f32| sides(at, bell, card).iter().map(|r| r[2] - r[1]).fold(0., f32::max);
        // the foot is still in the bell when the top is wide
        assert!((foot(0.32)[0] - 780.).abs() < 0.1 && widest(0.32) > 60.);
        assert!(widest(0.05) < 30.);
        let whole = sides(1., bell, card);
        assert!((whole[0][0] - 660.).abs() < 0.1 && (foot(1.)[0] - 750.).abs() < 0.1);
        assert!((widest(1.) - 340.).abs() < 0.1);
        assert!(whole.iter().all(|r| r.iter().all(|v| v.is_finite())));
    }
}
