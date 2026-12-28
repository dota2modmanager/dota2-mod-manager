//! The picture a Workshop tile is made of: what the tool changes, out of the player's own game where
//! the game has a picture for it, drawn here otherwise. `t`, 0 to 1, is how much the pointer is on
//! the tile: the things on it move apart. All of them stand in one frame, `w` by `h` below: the
//! tile less its margin and the line of its name.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui::{div, linear_color_stop, linear_gradient, prelude::*, px, Animation, AnimationExt, AnyElement, Context, Corners, Div, FontWeight, Image, Rgba};

use crate::icons::icon_filled;
use crate::theme::*;
use crate::Shell;

const FACES: [&str; 10] = [
    "lina", "pudge", "crystal_maiden", "axe", "invoker", "juggernaut", "drow_ranger", "mirana", "earthshaker", "rubick",
];
const SPELLS: [&str; 10] = [
    "crystal_maiden_freezing_field", "juggernaut_blade_fury", "lina_laguna_blade", "pudge_rot", "zuus_thundergods_wrath",
    "enigma_black_hole", "invoker_sun_strike", "phoenix_supernova", "faceless_void_chronosphere", "nevermore_requiem",
];
/// Mods of the catalog whose pictures have no writing across them, the front one last.
const MODS: [&str; 3] = ["Shadow%20Fiend%20Red%20Ruby", "Arc%20Warden%20The%20Space%20Legacy", "The%20Nuclear%20Arc%20Warden"];
/// The terrains the map is built on.
const LANDS: [&str; 3] = ["The Emerald Abyss", "Desert Terrain", "Immortal Gardens"];
/// As round as the tile inside its border.
const ROUND: f32 = RADIUS_MD - 1.;
/// From a tile's edge to the frame.
const MARGIN: f32 = 10.;

/// The line of a tile's name under the frame.
pub(super) fn foot(h: f32) -> f32 {
    (h * 0.24).clamp(28., 40.)
}

/// Dark under every theme: the words on a tile are white.
fn night() -> Rgba {
    gpui::rgb(0x0c0d12)
}

/// A picture as a thing lying on the tile: `x` is its middle, `y` its top.
fn card(pic: Option<Arc<Image>>, x: f32, y: f32, w: f32, h: f32, round: f32) -> Div {
    div()
        .absolute()
        .left(px(x - w / 2.))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded(px(round))
        .bg(gpui::rgb(0x23252e))
        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 4., 14.)])
        .when_some(pic, |d, p| d.child(crate::cover_shaped(p, Corners::all(px(round)), w / h)))
        // over the picture, or its edge would hide it
        .child(div().absolute().inset_0().rounded(px(round)).border_1().border_color(alpha(white(), 0.28)))
}

/// The side ones of three, next to the one in front.
const SIDE: f32 = 0.84;

/// How far from the middle the side ones stand: at the frame's edge under the pointer, a little in
/// from it otherwise, and never away from the one in front.
fn apart(w: f32, front: f32, side: f32, t: f32) -> f32 {
    ((w - side) / 2.).min((front + side) / 2. + 8.) - 14. * (1. - t)
}

/// Three cards, the last in the middle and in front. `cw` is the front one's width.
fn fan(pics: Vec<Option<Arc<Image>>>, cw: f32, w: f32, h: f32, t: f32) -> Div {
    div().absolute().inset_0().children(pics.into_iter().zip([-1., 1., 0.]).map(|(p, side): (_, f32)| {
        let share = if side == 0. { 1. } else { SIDE };
        card(p, w / 2. + side * apart(w, cw, cw * SIDE, t), h * (1. - share) / 2., cw * share, h * share, 9.)
    }))
}

/// Two rows of five, moving apart sideways.
fn tens(pics: Vec<Option<Arc<Image>>>, cw: f32, ch: f32, t: f32) -> Div {
    let cell = |p: Option<Arc<Image>>| {
        div().flex_none().relative().w(px(cw)).h(px(ch)).rounded(px(6.)).bg(gpui::rgb(0x23252e)).when_some(p, |d, p| d.child(crate::cover_shaped(p, Corners::all(px(6.)), cw / ch)))
    };
    let mut pics = pics.into_iter();
    let rows: Vec<Div> = (0..2).map(|_| div().flex().gap(px(4. + 6. * t)).children(pics.by_ref().take(5).map(cell).collect::<Vec<_>>())).collect();
    div().absolute().inset_0().flex().flex_col().items_center().justify_center().gap(px(6.)).children(rows)
}

/// What stands in the middle of a card of its own colour.
fn sign(shown: AnyElement, colour: Rgba) -> Div {
    div()
        .bg(linear_gradient(160., linear_color_stop(mix(colour, 0.42, night()), 0.), linear_color_stop(mix(colour, 0.1, night()), 1.)))
        .flex()
        .items_center()
        .justify_center()
        .child(shown)
}

/// Four cards across the whole frame, moving apart under the pointer.
fn hand(things: [Div; 4], cw: f32, w: f32, h: f32, t: f32) -> Div {
    let step = cw + 6. + 8. * t;
    div().absolute().inset_0().children(things.into_iter().enumerate().map(|(i, d)| {
        d.absolute()
            .left(px(w / 2. + (i as f32 - 1.5) * step - cw / 2.))
            .top_0()
            .w(px(cw))
            .h(px(h))
            .rounded(px(9.))
            .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 4., 14.)])
            .child(div().absolute().inset_0().rounded(px(9.)).border_1().border_color(alpha(white(), 0.28)))
    }))
}

/// The square shape keeps an upright picture in the middle: by its own it hangs out at the foot.
fn whole(pic: Arc<Image>) -> gpui::Img {
    gpui::img(pic).size_full().aspect_ratio(1.).object_fit(gpui::ObjectFit::Contain)
}

/// An emoticon, playing as it does in the chat while the pointer is on its tile.
fn emote(name: &'static str, frames: Vec<Arc<Image>>, plays: bool) -> AnyElement {
    let Some(first) = frames.first().cloned() else { return div().into_any_element() };
    if !plays {
        return whole(first).into_any_element();
    }
    let secs = frames.len() as f32 / 10.;
    div()
        .size_full()
        .with_animation(name, Animation::new(Duration::from_secs_f32(secs)).repeat().with_max_fps(10.), move |d, k| {
            d.child(whole(frames[((k * frames.len() as f32) as usize).min(frames.len() - 1)].clone()))
        })
        .into_any_element()
}

/// Two letters, Latin and Cyrillic, each on a card of its own.
fn letters(w: f32, h: f32, t: f32) -> Div {
    let cw = (h * 0.9).min((w - 20.) / 2.);
    div().absolute().inset_0().children([(-1., "Aa", 0x6fd3ff), (1., "Яя", 0xffc64a)].map(
        |(side, two, colour): (f32, &'static str, u32)| {
            let shown = div()
                .font_family(HEAD)
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_size(px((h * 0.42).min(cw * 0.5)))
                .text_color(white())
                .child(two);
            sign(shown.into_any_element(), gpui::rgb(colour))
                .absolute()
                .left(px(w / 2. + side * (cw / 2. + 3. + 6. * t) - cw / 2.))
                .top_0()
                .w(px(cw))
                .h(px(h))
                .rounded(px(9.))
                .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 4., 14.)])
                .child(div().absolute().inset_0().rounded(px(9.)).border_1().border_color(alpha(white(), 0.28)))
        },
    ))
}

/// A map, and in front of it the frames a second going up.
fn lighter_map(pic: Option<Arc<Image>>, w: f32, h: f32, t: f32) -> Div {
    let ph = h * 0.32;
    let pw = ph * 1.95;
    let bars = [0.3, 0.5, 0.74, 1.].map(|s: f32| div().w(px(ph * 0.13)).h(px(ph * 0.58 * s * (0.72 + 0.28 * t))).rounded(px(2.)).bg(mix(installed(), s, gpui::rgb(0xff8a3c))));
    let gauge = card(None, w - 8. - pw / 2., h - 8. - ph, pw, ph, 8.)
        .bg(alpha(night(), 0.94))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(ph * 0.16))
        .child(icon_filled("speed", ph * 0.62).text_color(installed()))
        .child(div().h(px(ph * 0.58)).flex().items_end().gap(px(ph * 0.07)).children(bars));
    div().absolute().inset_0().child(card(pic, w / 2., 0., w, h, 9.)).child(gauge)
}

/// Pictures for the menu, the front one a clip: what plays it, and how far it is.
fn clips(pics: Vec<Option<Arc<Image>>>, all: f32, h: f32, t: f32) -> Div {
    let d = h * 0.36;
    // the pictures are three by two
    let w = (h * 1.5).min(all * 0.56);
    let front = div()
        .absolute()
        .left(px((all - w) / 2.))
        .top_0()
        .w(px(w))
        .h(px(h))
        .child(
            div()
                .absolute()
                .left(px((w - d) / 2.))
                .top(px((h - d) / 2.))
                .size(px(d))
                .rounded_full()
                .bg(alpha(night(), 0.65))
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.6 + 0.4 * t)
                .child(icon_filled("play_arrow", d * 0.72).text_color(white())),
        )
        .child(div().absolute().left(px(10.)).bottom(px(9.)).w(px(w - 20.)).h(px(3.)).rounded_full().bg(alpha(white(), 0.3)))
        .child(div().absolute().left(px(10.)).bottom(px(9.)).w(px((w - 20.) * (0.25 + 0.5 * t))).h(px(3.)).rounded_full().bg(white()));
    fan(pics, w, all, h, t).child(front)
}

/// A record coming out of its sleeve.
fn record(pic: Option<Arc<Image>>, w: f32, h: f32, t: f32) -> Div {
    let side = h;
    // the picture is three by two
    let cover = (h * 1.5).min(w * 0.62);
    let out = (w - cover).min(side * 0.72) - 16. * (1. - t);
    let left = (w - cover - out) / 2.;
    let ring = |share: f32, colour: Rgba| {
        let d = side * share;
        div().absolute().left(px((side - d) / 2.)).top(px((side - d) / 2.)).size(px(d)).rounded_full().border_1().border_color(colour)
    };
    let disc = div()
        .absolute()
        .left(px(left + cover + out - side * 0.94))
        .top(px(side * 0.03))
        .size(px(side * 0.94))
        .child(ring(0.94, alpha(white(), 0.35)).left_0().top_0().bg(gpui::rgb(0x08090c)))
        .children([0.78, 0.64, 0.5].map(|s| ring(s, alpha(white(), 0.13)).left(px(side * (0.94 - s) / 2.)).top(px(side * (0.94 - s) / 2.))))
        .child(ring(0.32, alpha(white(), 0.2)).left(px(side * 0.31)).top(px(side * 0.31)).bg(gpui::rgb(0x3d7dff)))
        .child(ring(0.06, white()).left(px(side * 0.44)).top(px(side * 0.44)).bg(white()));
    div().absolute().inset_0().child(disc).child(card(pic, left + cover / 2., 0., cover, h, 9.))
}

/// Three spells as the effect editor's own preview shows them, the middle one in front.
static SPELL_LIGHTS: LazyLock<[Arc<Image>; 3]> = LazyLock::new(|| {
    webp([
        include_bytes!("../../assets/studio/chronosphere.webp").as_slice(),
        include_bytes!("../../assets/studio/dream-coil.webp").as_slice(),
        include_bytes!("../../assets/studio/chaos-meteor.webp").as_slice(),
    ])
});

/// The game's own cursor, and two of its shape in other colours behind it: the game's cursor packs
/// are 32 pixels across, too few for a tile.
static CURSORS: LazyLock<[Arc<Image>; 3]> = LazyLock::new(|| {
    webp([
        include_bytes!("../../assets/studio/cursor-moon.webp").as_slice(),
        include_bytes!("../../assets/studio/cursor-chaos.webp").as_slice(),
        include_bytes!("../../assets/studio/cursor-dota.webp").as_slice(),
    ])
});

fn webp(files: [&[u8]; 3]) -> [Arc<Image>; 3] {
    files.map(|b| Arc::new(Image::from_bytes(gpui::ImageFormat::Webp, b.to_vec())))
}

fn cursors(w: f32, h: f32, t: f32) -> Div {
    div().absolute().inset_0().children(CURSORS.iter().zip([1., -1., 0.]).map(|(pic, at): (_, f32)| {
        let d = h * if at == 0. { 1. } else { SIDE };
        let x = w / 2. + at * apart(w, h, h * SIDE, t);
        div().absolute().left(px(x - d / 2.)).top(px((h - d) / 2.)).size(px(d)).child(whole(pic.clone()))
    }))
}

fn orbs(w: f32, h: f32, t: f32) -> Div {
    let places = [(-1., 0x6a4dff), (1., 0xd05cff), (0., 0xff7a2c)];
    div().absolute().inset_0().children(SPELL_LIGHTS.iter().zip(places).map(|(pic, (at, light)): (_, (f32, u32))| {
        let d = h * if at == 0. { 1. } else { SIDE };
        let x = w / 2. + at * apart(w, h, h * SIDE, t);
        card(Some(pic.clone()), x, (h - d) / 2., d, d, d / 2.).shadow(vec![shadow_of(alpha(gpui::rgb(light), 0.3 + 0.35 * t), 0., 0., 12. + 8. * t)])
    }))
}

/// A sound, as long as the tile is wide; it swells under the pointer.
fn wave(w: f32, h: f32, t: f32) -> Div {
    let n = (w / 9.) as usize;
    div().absolute().inset_0().flex().items_center().justify_center().gap(px(4.)).children((0..n).map(|i| {
        let x = i as f32;
        let ends = (std::f32::consts::PI * (x + 0.5) / n as f32).sin();
        let share = ((x * 0.9).sin() * 0.5 + (x * 2.3 + 1.).sin() * 0.3 + (x * 0.37).cos() * 0.2).abs().max(0.08) * ends;
        let tall = (h * share * (0.75 + 0.25 * t)).max(4.);
        div().w(px(4.)).h(px(tall)).flex_none().rounded(px(2.)).bg(alpha(white(), 0.45 + 0.5 * share))
    }))
}

/// What the interface tile is made of, all out of the game.
struct Hud {
    land: Option<Arc<Image>>,
    minimap: Option<Arc<Image>>,
    hero: Option<Arc<Image>>,
    spells: Vec<Option<Arc<Image>>>,
}

/// A match on a screen with its interface; the hero's panel is taken up under the pointer.
fn hud(parts: Hud, w: f32, h: f32, t: f32) -> Div {
    let pic = |p: Option<Arc<Image>>, pw: f32, ph: f32| {
        div().flex_none().w(px(pw)).h(px(ph)).rounded(px(2.)).bg(gpui::rgb(0x23252e)).when_some(p, |d, p| d.child(crate::cover_shaped(p, Corners::all(px(2.)), pw / ph)))
    };
    let bar = |colour: u32, share: f32| div().h(px(h * 0.055)).w(gpui::relative(share)).rounded(px(1.)).bg(gpui::rgb(colour));
    let map = h * 0.5;
    let spell = (h * 0.26).min((w - map - 40.) / 5.2);
    let (pw, ph) = (spell * 5.15 + 17., spell + h * 0.11 + 14.);
    let panel = div()
        .absolute()
        .left(px(map + 8. + (w - map - 8. - pw) / 2.))
        .top(px((h - ph - 5.) * (1. - 0.45 * t)))
        .p(px(3.))
        .flex()
        .gap(px(3.))
        .rounded(px(4.))
        .bg(alpha(night(), 0.92))
        .border_1()
        .border_color(alpha(white(), 0.2 + 0.7 * t))
        .shadow(vec![shadow_of(alpha(white(), 0.35 * t), 0., 0., 12.)])
        .child(pic(parts.hero, spell * 1.15, spell + h * 0.11 + 4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().flex().gap(px(2.)).children(parts.spells.into_iter().map(|p| pic(p, spell, spell))))
                .child(bar(0x3fae4a, 1.))
                .child(bar(0x3b78e0, 0.8)),
        );
    div()
        .absolute()
        .inset_0()
        .child(card(parts.land, w / 2., 0., w, h, 9.))
        .child(pic(parts.minimap, map, map).absolute().left(px(5.)).top(px(h - map - 5.)).border_1().border_color(alpha(white(), 0.35)))
        .child(panel)
}

/// Queen of Pain's scream: the icon of her ultimate, the sound going out of it both ways.
fn scream(pic: Option<Arc<Image>>, w: f32, h: f32, t: f32) -> Div {
    let d = h * (0.32 + 0.04 * t);
    div().absolute().inset_0().child(wave(w, h, t)).child(card(pic, w / 2., 0., h, h, 12.)).child(
        card(None, (w + h) / 2., h - d, d, d, d / 2.)
            .bg(gpui::rgb(0xc2264e))
            .flex()
            .items_center()
            .justify_center()
            .child(icon_filled("volume_up", d * 0.62).text_color(white())),
    )
}

/// An ability's tooltip: its icon, and beside it the lines of its text, fanning out a little.
fn tooltip(pic: Option<Arc<Image>>, w: f32, h: f32, t: f32) -> Div {
    let cw = (h * 2.1).min(w - 12.);
    let side = (h * 0.56).min(cw * 0.34);
    let pad = (h * 0.1).min(12.);
    let lines = [(0.62, 0.9), (1., 0.45), (0.86, 0.45), (0.7, 0.45)].map(|(share, seen): (f32, f32)| {
        div()
            .h(px((h * 0.055).clamp(3., 7.)))
            .w(gpui::relative(share * (0.86 + 0.14 * t)))
            .rounded_full()
            .bg(alpha(white(), seen))
    });
    div().absolute().inset_0().child(
        card(None, w / 2., h * 0.08, cw, h * 0.84, 10.)
            .flex()
            .items_center()
            .gap(px(pad))
            .px(px(pad))
            .child(card(pic, side / 2., 0., side, side, 8.).relative().flex_none())
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(h * (0.06 + 0.04 * t))).children(lines)),
    )
}

/// Three cards of the catalog.
fn cards(pics: Vec<Option<Arc<Image>>>, w: f32, h: f32, t: f32) -> Div {
    let cw = (h * 1.36).min(w * 0.5);
    let line = |share: f32, seen: f32| div().h(px(3.)).w(gpui::relative(share)).rounded_full().bg(alpha(white(), seen));
    div().absolute().inset_0().children(pics.into_iter().zip([-1., 1., 0.]).map(|(p, side): (_, f32)| {
        let share = if side == 0. { 1. } else { SIDE };
        let (sw, sh) = (cw * share, h * share);
        let (pw, ph) = (sw - 10., sh - 27.);
        card(None, w / 2. + side * apart(w, cw, cw * SIDE, t), (h - sh) / 2., sw, sh, 9.).child(
            div()
                .absolute()
                .inset_0()
                .p(px(5.))
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(div().w(px(pw)).h(px(ph)).flex_none().when_some(p, |d, p| d.child(crate::cover_shaped(p, Corners::all(px(5.)), pw / ph))))
                .child(line(0.8, 0.8))
                .child(line(0.5, 0.35)),
        )
    }))
}

impl Shell {
    /// `tw` and `th` are the tile's own size.
    pub(super) fn studio_scene(&mut self, id: &str, tw: f32, th: f32, t: f32, cx: &mut Context<Self>) -> AnyElement {
        let (w, h) = (tw - 2. * MARGIN, th - MARGIN - foot(th));
        let shown: AnyElement = match id {
            "map-make" => fan(LANDS.iter().map(|n| self.item_icon(n, cx)).collect(), (h * 1.62).min(w * 0.5), w, h, t).into_any_element(),
            "portraits" => fan(["pudge", "crystal_maiden", "lina"].iter().map(|f| self.portrait(f, cx)).collect(), (h * 0.78).min(w * 0.46), w, h, t).into_any_element(),
            "effects" => orbs(w, h, t).into_any_element(),
            "background" => {
                let pics = ["Dread Ascendance Loading Screen", "The Frostborne Wayfarer Loading Screen", "Crescent Loading Screen"];
                clips(pics.iter().map(|n| self.item_icon(n, cx)).collect(), w, h, t).into_any_element()
            }
            "music" => record(self.item_icon("Heroes Within Music Pack", cx), w, h, t).into_any_element(),
            // what its window has: a hero's look, a ward, Dota Plus, an emoticon
            "match" => {
                let cw = (w - 3. * 14.) / 4.;
                let pic = |p: Option<Arc<Image>>| div().bg(gpui::rgb(0x23252e)).when_some(p, |d, p| d.child(crate::cover_shaped(p, Corners::all(px(9.)), cw / h)));
                let plus = div().size(px((h * 0.78).min(cw * 0.9))).when_some(self.interface_picture("dota_plus/dotaplus_logo", cx), |d, p| d.child(whole(p)));
                let side = (h * 0.5).min(cw * 0.29);
                let faces = ["happy", "laugh", "cool"].map(|n| div().size(px(side)).child(emote(n, self.emoticon(n, cx), t > 0.)));
                let things = [
                    pic(self.portrait_by_name("Axe", cx)),
                    pic(self.item_icon("Eyeball Fetish", cx)),
                    sign(plus.into_any_element(), gpui::rgb(0xffc64a)),
                    sign(div().flex().gap(px(cw * 0.03)).children(faces).into_any_element(), gpui::rgb(0x6fd3ff)),
                ];
                hand(things, cw, w, h, t).into_any_element()
            }
            "ability-icons" => {
                let side = ((h - 6.) / 2.).min((w - 40.) / 5.);
                tens(SPELLS.iter().map(|s| self.spell_icon(s, cx)).collect(), side, side, t).into_any_element()
            }
            "ability-texts" => tooltip(self.spell_icon("invoker_sun_strike", cx), w, h, t).into_any_element(),
            "grids" => tens(FACES.iter().map(|f| self.portrait(f, cx)).collect(), (w - 40.) / 5., (h - 6.) / 2., t).into_any_element(),
            "hud" => {
                let parts = Hud {
                    land: self.item_icon("Seasonal Terrain - Spring", cx),
                    minimap: self.interface_picture("hud/dota_psd.vtex", cx),
                    hero: self.portrait("juggernaut", cx),
                    spells: ["juggernaut_blade_fury", "juggernaut_healing_ward", "juggernaut_blade_dance", "juggernaut_omni_slash"].iter().map(|s| self.spell_icon(s, cx)).collect(),
                };
                hud(parts, w, h, t).into_any_element()
            }
            "sounds" => scream(self.spell_icon("queenofpain_sonic_wave", cx), w, h, t).into_any_element(),
            "decor" => lighter_map(self.item_icon("Default Terrain", cx), w, h, t).into_any_element(),
            "rank" => {
                let medal = |s: &Self, name: &str, at: f32| {
                    let d = h * if at == 0. { 1. } else { SIDE };
                    div()
                        .absolute()
                        .left(px((w - d) / 2. + at * apart(w, h, h * SIDE, t)))
                        .top(px((h - d) / 2.))
                        .size(px(d))
                        .when_some(s.studio.rank.medals.get(name).cloned(), |d, p| d.child(whole(p)))
                };
                if self.studio.rank.medals.is_empty() {
                    div().absolute().top_0().left(px((w - h) / 2.)).child(super::profile_badges::badge("military_tech", 3, h)).into_any_element()
                } else {
                    div().absolute().inset_0().child(medal(self, "rank7", -1.)).child(medal(self, "rank6", 1.)).child(medal(self, "rank8", 0.)).into_any_element()
                }
            }
            "cursor" => cursors(w, h, t).into_any_element(),
            "font" => letters(w, h, t).into_any_element(),
            _ => {
                let pics = MODS.iter().map(|m| self.picture(&format!("assets/previews/heroes/{m}.webp"), cx)).collect();
                cards(pics, w, h, t).into_any_element()
            }
        };
        let tint = mix(primary(), 0.16, night());
        div()
            .absolute()
            .top_0()
            .left_0()
            .w(px(tw))
            .h(px(th))
            .overflow_hidden()
            .rounded(px(ROUND))
            .bg(linear_gradient(160., linear_color_stop(tint, 0.), linear_color_stop(night(), 1.)))
            .child(div().absolute().left(px(MARGIN)).top(px(MARGIN)).w(px(w)).h(px(h)).child(shown))
            .into_any_element()
    }
}
