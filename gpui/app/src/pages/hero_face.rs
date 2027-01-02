//! The heroes of the grid as the game's own shows them (hero_grid_new.css, tooltip_hero_card.css):
//! the picture of what the hero wears, and under the pointer a larger card over him with his name,
//! in which his portrait comes alive.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gpui::{div, prelude::*, px, relative, rgba, Context, FontWeight, Image, ObjectFit, RenderImage, SharedString};
use serde_json::Value;

use super::mod_movie::{let_go, to_image};
use crate::previews::from_data_uri;
use crate::theme::*;
use crate::Shell;

/// `#DefaultContents` beside a hero of the grid: 151 by 200 over 49.5 by 86.25.
const CARD_W: f32 = 151. / 49.5;
const CARD_H: f32 = 200. / 86.25;
/// `#HeroName`: its letters to the card's width.
const NAME: f32 = 16. / 151.;

static RUNS: AtomicU64 = AtomicU64::new(1);

struct Still {
    uri: String,
    image: Arc<Image>,
}

#[derive(Default)]
struct Face {
    /// what he wears has a picture of its own
    still: Option<Still>,
    movie: Option<String>,
}

#[derive(Default)]
pub struct HeroFaces {
    faces: HashMap<String, Face>,
    /// raised by every question, so that only the last one's answer is taken
    asked: u64,
    /// the hero under the pointer
    over: Option<String>,
    player: Option<crate::video::Player>,
    frame: Option<Arc<RenderImage>>,
    run: u64,
}

impl HeroFaces {
    pub(crate) fn stop(&mut self) {
        self.over = None;
        self.player = None;
        self.run = 0;
        let_go(&mut self.frame.take().into_iter().collect());
    }

    /// The picture that stands for the hero in place of his stock one.
    pub fn still(&self, id: &str) -> Option<Arc<Image>> {
        self.faces.get(id)?.still.as_ref().map(|s| s.image.clone())
    }

    /// The movie's newest picture, while the pointer is on this hero.
    fn frame_of(&self, id: &str) -> Option<Arc<RenderImage>> {
        self.frame.clone().filter(|_| self.over.as_deref() == Some(id))
    }
}

impl Shell {
    /// Asks what the heroes look like now: the mods, the picks or the game's own inventory changed.
    pub fn load_hero_faces(&mut self, cx: &mut Context<Self>) {
        if self.items.is_none() {
            return;
        }
        self.hero_faces.asked += 1;
        let asked = self.hero_faces.asked;
        self.call("cosmetics:heroFaces", vec![], cx, move |this, r, cx| {
            let Some(map) = r.ok().filter(|v| v["error"].is_null()).and_then(|v| v.as_object().cloned()) else { return };
            if this.hero_faces.asked != asked {
                return;
            }
            let mut old = std::mem::take(&mut this.hero_faces.faces);
            let mut face = |id: &str, v: &Value| {
                let still = v["still"].as_str().and_then(|uri| {
                    let same = old.remove(id).and_then(|f| f.still).filter(|s| s.uri == uri);
                    same.or_else(|| Some(Still { uri: uri.into(), image: from_data_uri(uri)? }))
                });
                Face { still, movie: v["movie"].as_str().map(str::to_string) }
            };
            this.hero_faces.faces = map.iter().map(|(id, v)| (id.clone(), face(id, v))).collect();
            cx.notify();
        });
    }

    /// The pointer came onto a hero of the grid or left him.
    pub(super) fn hero_hovered(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if !on && self.hero_faces.over.as_deref() != Some(id) {
            return;
        }
        self.hero_faces.stop();
        cx.notify();
        if !on {
            return;
        }
        self.hero_faces.over = Some(id.to_string());
        if self.off("movies").is_some() {
            return;
        }
        let Some(movie) = self.hero_faces.faces.get(id).and_then(|f| f.movie.clone()) else { return };
        let lib = match crate::video::libav(self.dota_path.as_deref()) {
            Ok(l) => l,
            // the card keeps its picture
            Err(e) => return log::warn!("video: {e}"),
        };
        self.hero_faces.player = Some(crate::video::Player::start(Some(lib), movie.as_ref(), 512));
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        self.hero_faces.run = run;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(crate::rest::tick(8)).await;
            let go = this.update(cx, |this, cx| {
                let shown = this.heroes_on_show();
                let f = &mut this.hero_faces;
                if f.run != run {
                    return false;
                }
                let Some(p) = f.player.as_mut().filter(|_| shown) else {
                    f.stop();
                    return false;
                };
                if let Some(e) = p.failure().filter(|_| !p.running()) {
                    log::warn!("video: {e}");
                    f.player = None;
                    return false;
                }
                if let Some(pic) = p.take().and_then(to_image) {
                    let_go(&mut f.frame.replace(pic).into_iter().collect());
                    cx.notify();
                }
                true
            });
            if !matches!(go, Ok(true)) {
                break;
            }
        })
        .detach();
    }

    pub(crate) fn hero_face_rest(&mut self, on: bool) {
        if let Some(p) = &self.hero_faces.player {
            p.pause(on);
        }
    }

    /// The card over a hero of the grid: `tile` is the hero's width there, `edge` how far
    /// its middle is from the window's right side, where that is near. It takes no presses, those go to the hero under it.
    pub(super) fn hero_card(&self, id: &str, name: &str, still: Option<Arc<Image>>, tile: f32, edge: Option<f32>) -> crate::feel::Felt {
        let frame = self.hero_faces.frame_of(id);
        let shift = edge.map_or(0., |e| (e - tile * CARD_W / 2. - 6.).min(0.));
        let name: SharedString = crate::words::catalog_label(name).to_uppercase().into();
        crate::feel::felt("card", move |t| {
            let over = div().absolute().top_0().left_0().size_full();
            if t == 0. {
                return over.into_any_element();
            }
            let grown = 0.8 + 0.2 * t;
            let (w, h) = (CARD_W * grown, CARD_H * grown);
            let letters = (tile * CARD_W * NAME * grown).max(9.);
            let card = div()
                .absolute()
                .left(relative((1. - w) / 2.))
                .top(relative((1. - h) / 2.))
                .ml(px(shift * t))
                .w(relative(w))
                .h(relative(h))
                .opacity(t)
                .overflow_hidden()
                .border_2()
                .border_color(rgba(0x000000ff))
                .bg(rgba(0x000000ff))
                .shadow(vec![shadow_of(shadow_ink(0.7), 0., 6., 24.)])
                .child(match (frame, still) {
                    (Some(f), _) => gpui::img(f).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                    (None, Some(s)) => gpui::img(s).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                    _ => div().into_any_element(),
                })
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .px(px(4.))
                        .pt(px(4.))
                        .pb(px(2.))
                        .bg(rgba(0x000000cc))
                        .font_family(HEAD)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(letters))
                        .line_height(px(letters * 1.2))
                        .text_center()
                        .text_color(white())
                        .child(name),
                );
            over.child(gpui::deferred(card)).into_any_element()
        })
    }
}
