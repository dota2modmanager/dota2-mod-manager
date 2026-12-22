//! What the app's own themes add to the window (renderer/styles/themes.css 239-366): the gradient
//! line that pans along the title bar, the two soft patches of colour in the corners, and the
//! backlight of RGB, Plasma and Toxic, which pulses between two colours on the main buttons, the
//! card under the pointer and under the bar. GPUI paints a shadow under the whole box and it shows
//! through a see-through card, so the glow here is rings: borders of a colour, one outside another,
//! fading as they go, never a shadow.

use std::time::Duration;

use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, relative, Animation, AnimationExt, AnyElement, Div, Rgba,
};

use crate::theme::*;

/// `glowOut`: opacity 1, 0, 1 over a round (ease-in-out), and `glowIn` its other half.
pub fn pulse_out(k: f32) -> f32 {
    0.5 + 0.5 * (std::f32::consts::TAU * k).cos()
}

pub fn pulse_in(k: f32) -> f32 {
    1. - pulse_out(k)
}

/// A repeating turn, drawn at most thirty times a second; asked for frames only while it is on screen.
fn looping(secs: f32) -> Animation {
    Animation::new(Duration::from_secs_f32(secs)).repeat().with_max_fps(30.)
}

/// `#titlebar::after`: the theme's trim, every stop of it, twice as wide as the bar and panning
/// half its width once a round (`rainbowPan`), so the end of the first copy is the start of the next.
pub fn trim_line(p: Palette) -> Option<AnyElement> {
    let stops = p.trim_stops?;
    let strip = || {
        div().w(relative(0.5)).h_full().flex().children((0..stops.n - 1).map(|i| {
            div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(stops.c[i], 0.), linear_color_stop(stops.c[i + 1], 1.)))
        }))
    };
    Some(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(-1.))
            .h(px(2.))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(relative(2.))
                    .flex()
                    .child(strip())
                    .child(strip())
                    .with_animation("trimPan", looping(p.trim_pan), |d, k| d.left(relative(-k / 2.))),
            )
            .into_any_element(),
    )
}

/// `--theme-glow`: a soft patch in the top right corner and another in the bottom left, still.
pub fn backlight_patches(p: Palette) -> Vec<AnyElement> {
    let Some((top, bottom)) = p.bg_glow else { return vec![] };
    let patch = |c: Rgba| div().absolute().size(px(640.)).rounded_full().shadow(vec![shadow_of(c, 0., 0., 110.)]);
    vec![
        patch(top).top(px(-320.)).right(px(-320.)).into_any_element(),
        patch(bottom).bottom(px(-320.)).left(px(-320.)).into_any_element(),
    ]
}

/// One ring of a glow: `d` px from the box's edge (inside when positive), `a` of the colour.
fn ring(c: Rgba, d: f32, a: f32, radius: Option<f32>) -> Div {
    let r = div().absolute().top(px(d)).left(px(d)).right(px(d)).bottom(px(d)).border_1().border_color(alpha(c, a));
    match radius {
        Some(r0) => r.rounded(px((r0 - d).max(0.))),
        None => r.rounded_full(),
    }
}

/// The two colours of a glow, each in rings that fade the further they go, `glowOut` and `glowIn`
/// against each other. `inside` draws them inward from the edge (a card clips what is outside it).
fn rings(g: Glow, inside: bool, radius: Option<f32>) -> AnyElement {
    let side = if inside { 1. } else { -1. };
    let layer = |c: Rgba| {
        div().absolute().size_full().children([(0., 0.9), (1., 0.45), (2., 0.22), (3., 0.10)].map(move |(i, a)| ring(c, side * i, a, radius)))
    };
    div()
        .absolute()
        .size_full()
        .child(layer(g.a).with_animation("glowOut", looping(g.secs), |d, k| d.opacity(pulse_out(k))))
        .child(layer(g.b).with_animation("glowIn", looping(g.secs), |d, k| d.opacity(pulse_in(k))))
        .into_any_element()
}

/// `.btn-primary::before/::after`: the pill's backlight, round it.
pub fn button_rings(g: Glow) -> AnyElement {
    rings(g, false, None)
}

/// `.card:hover::before/::after`: the card's backlight, inside its edge.
pub fn card_rings(g: Glow, radius: f32) -> AnyElement {
    rings(g, true, Some(radius))
}

/// `#titlebar` box-shadow and `::before`: the glow of the colour a over the bar's bottom edge, and a line of b.
pub fn titlebar_glow(g: Glow) -> AnyElement {
    let clear = alpha(g.a, 0.);
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(8.))
        .child(
            div()
                .absolute()
                .size_full()
                .bg(linear_gradient(180., linear_color_stop(clear, 0.), linear_color_stop(alpha(g.a, 0.35), 1.)))
                .with_animation("barGlowOut", looping(g.secs), |d, k| d.opacity(pulse_out(k))),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(2.))
                .bg(alpha(g.b, 0.8))
                .with_animation("barGlowIn", looping(g.secs), |d, k| d.opacity(pulse_in(k))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_colours_take_turns() {
        assert_eq!((pulse_out(0.), pulse_in(0.)), (1., 0.));
        assert!((pulse_out(0.5)).abs() < 1e-6 && (pulse_in(0.5) - 1.).abs() < 1e-6);
        assert!((pulse_out(0.25) + pulse_in(0.25) - 1.).abs() < 1e-6);
    }
}
