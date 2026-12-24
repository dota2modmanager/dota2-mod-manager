//! What the app's own themes add to the window (renderer/styles/themes.css 239-366): the gradient
//! line that pans along the title bar, the two soft patches of colour in the corners, and the
//! backlight of RGB, Plasma and Toxic, which pulses between two colours behind the main buttons,
//! round the card under the pointer, beside the open section of Settings and under the bar.

use std::cell::Cell;
use std::time::Duration;

use gpui::{div, linear_color_stop, linear_gradient, prelude::*, px, relative, AnyElement, Context, Div, Rgba, Window};

use crate::theme::*;

/// `glowOut`: opacity 1, 0, 1 over a round (ease-in-out), and `glowIn` its other half.
pub fn pulse_out(k: f32) -> f32 {
    0.5 + 0.5 * (std::f32::consts::TAU * k).cos()
}

pub fn pulse_in(k: f32) -> f32 {
    1. - pulse_out(k)
}

/// How often the lights are drawn anew. They turn over seconds, so fifteen steps a second read as
/// smooth, and one clock for all of them keeps the window from drawing itself for each.
const BEAT: Duration = Duration::from_millis(66);

thread_local! {
    /// something in this frame turns by itself
    static TURNS: Cell<bool> = const { Cell::new(false) };
    /// the next beat is on its way
    static WAITING: Cell<bool> = const { Cell::new(false) };
}

/// The moment of a round of `secs`, 0 to 1, the same for the whole window; the window goes on drawing.
pub fn round(secs: f32) -> f32 {
    static BORN: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    TURNS.set(true);
    (BORN.elapsed().as_secs_f32() / secs).fract()
}

/// After a frame is built: the next one in a beat, if something in it turns and the window is the one
/// in use. Behind another window, or in the tray, the lights stand still and cost nothing.
pub fn beat(window: &Window, cx: &mut Context<crate::Shell>) {
    if !TURNS.take() || WAITING.get() || !window.is_window_active() || cx.reduce_motion() {
        return;
    }
    WAITING.set(true);
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(BEAT).await;
        WAITING.set(false);
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

/// `#titlebar::after`: the theme's trim, every stop of it, twice as wide as the bar and panning
/// half its width once a round (`rainbowPan`), so the end of the first copy is the start of the next.
pub fn trim_line(p: Palette) -> Option<AnyElement> {
    let stops = p.trim_stops?;
    let strip = || div().w(relative(0.5)).h_full().flex().children(strips(stops, false));
    Some(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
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
                    .left(relative(-round(p.trim_pan) / 2.)),
            )
            .into_any_element(),
    )
}

/// `--theme-glow`: a soft patch in the top right corner and another in the bottom left, still. The
/// css fades from the corner outward; here it is the blur of a circle about the corner.
pub fn backlight_patches(p: Palette) -> Vec<AnyElement> {
    let Some((top, bottom)) = p.bg_glow else { return vec![] };
    const SIDE: f32 = 520.;
    let patch = |c: Rgba| div().absolute().size(px(SIDE)).rounded_full().shadow(vec![shadow_of(c, 0., 0., 300.)]);
    vec![
        patch(top).top(px(-SIDE / 2.)).right(px(-SIDE / 2.)).into_any_element(),
        patch(bottom).bottom(px(-SIDE / 2.)).left(px(-SIDE / 2.)).into_any_element(),
    ]
}

/// The backlight's two colours as they are now: `glowOut` and `glowIn` against each other.
pub fn turns(g: Glow) -> [Rgba; 2] {
    let k = round(g.secs);
    [alpha(g.a, pulse_out(k)), alpha(g.b, pulse_in(k))]
}

/// What a main button of a theme wears over its plain colour: the light behind it (RGB, Plasma,
/// Toxic), then the theme's own gradient, every colour of it. The words go over both. The glow is a
/// shadow, which GPUI paints under the whole box: the gradient, opaque, hides the middle of it.
pub fn button_light(p: Palette) -> Vec<AnyElement> {
    let over = || div().absolute().top(px(-1.)).left(px(-1.)).right(px(-1.)).bottom(px(-1.));
    let mut out = vec![];
    if let Some(g) = p.glow {
        let light = turns(g).into_iter().flat_map(|c| [shadow_of(c, 0., 0., 18.), shadow_of(c, 0., 0., 4.)]);
        out.push(over().rounded_full().shadow(light.collect()).into_any_element());
    }
    if let Some(stops) = p.btn_stops {
        out.push(over().flex().children(strips(stops, true)).into_any_element());
    } else if let Some((a, b)) = p.btn {
        out.push(over().rounded_full().bg(linear_gradient(p.btn_angle, linear_color_stop(a, 0.), linear_color_stop(b, 1.))).into_any_element());
    }
    out
}

/// A gradient of many colours: GPUI has two to one, so it is a strip for each pair. `pill`: the two
/// ends are round.
pub fn strips(stops: Stops, pill: bool) -> impl Iterator<Item = Div> {
    let n = stops.n - 1;
    (0..n).map(move |i| {
        div()
            .flex_1()
            .h_full()
            .when(pill && i == 0, |d| d.rounded_l_full())
            .when(pill && i + 1 == n, |d| d.rounded_r_full())
            .bg(linear_gradient(90., linear_color_stop(stops.c[i], 0.), linear_color_stop(stops.c[i + 1], 1.)))
    })
}

/// `.card:hover::before/::after`: the line of the backlight along the card's edge, `t` of it lit.
pub fn card_light(g: Glow, radius: f32, t: f32) -> AnyElement {
    let line = |c: Rgba| div().absolute().size_full().rounded(px(radius)).border_1().border_color(alpha(c, t));
    div().absolute().size_full().children(turns(g).map(line)).into_any_element()
}

/// `.set-nav-item.active`: the open section's light, a bar at its left end.
pub fn nav_light(g: Glow) -> AnyElement {
    let bar = |c: Rgba| div().absolute().left_0().top(px(7.)).bottom(px(7.)).w(px(3.)).rounded_full().bg(c).shadow(vec![shadow_of(c, 0., 0., 10.)]);
    div().absolute().size_full().top_0().left_0().children(turns(g).map(bar)).into_any_element()
}

/// `#titlebar` box-shadow and `::before`: the glow of the two colours over the bar's bottom edge.
pub fn titlebar_glow(g: Glow) -> AnyElement {
    let glow = |c: Rgba| {
        let up = linear_gradient(180., linear_color_stop(alpha(c, 0.), 0.), linear_color_stop(alpha(c, 0.32), 1.));
        div().absolute().size_full().bg(up)
    };
    div().absolute().left_0().right_0().bottom_0().h(px(12.)).children(turns(g).map(glow)).into_any_element()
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
