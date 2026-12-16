//! The own sounds window of the Workshop (renderer/catalog/sounds/SoundModal.tsx, SoundHeroes.tsx,
//! wav.ts, views/catalog/sounds.ts): a hero (or the game's own sounds: match found, pings, runes),
//! one of his events, a file, instead of the game's sound or over it, then the build. The browser
//! decodes any format; there is no decoder crate here, so a WAV file is read by hand (8, 16, 24
//! and 32 bit PCM and float, any rate and channels) and anything else says it cannot be read.
//! There is no listening to the chosen file yet.

use std::sync::Arc;

use base64::Engine;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};
use serde_json::json;

use super::studio::StudioTool;
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

/// wav.ts MAX_SECONDS, RATE and PEAK.
const MAX_SECONDS: f32 = 30.;
const RATE: u32 = 44100;
const PEAK: f32 = 0.89;

/// wav.ts encodeWav: mono samples as a 16-bit PCM WAV, brought down to PEAK when louder, with a
/// short fade at the end against a click.
pub fn encode_wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let peak = samples.iter().fold(0f32, |p, s| p.max(s.abs()));
    let gain = if peak > PEAK { PEAK / peak } else { 1. };
    let fade = samples.len().min((rate as f32 * 0.01).round() as usize);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + samples.len() as u32 * 2).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
    for (i, s) in samples.iter().enumerate() {
        let left = samples.len() - i;
        let v = s * gain * if left < fade { left as f32 / fade as f32 } else { 1. };
        out.extend_from_slice(&((v * 32767.).round().clamp(-32768., 32767.) as i16).to_le_bytes());
    }
    out
}

/// The WAV's samples mixed to mono, and its rate; None for anything this does not read.
fn read_wav(b: &[u8]) -> Option<(Vec<f32>, u32)> {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let (mut at, mut fmt, mut data) = (12usize, None, None);
    while at + 8 <= b.len() {
        let size = u32::from_le_bytes(b[at + 4..at + 8].try_into().ok()?) as usize;
        let body = &b[(at + 8).min(b.len())..(at + 8 + size).min(b.len())];
        match &b[at..at + 4] {
            b"fmt " if body.len() >= 16 => fmt = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    let (fmt, data) = (fmt?, data?);
    let tag = u16::from_le_bytes([fmt[0], fmt[1]]);
    // WAVE_FORMAT_EXTENSIBLE keeps the real tag at the start of its sub format
    let tag = if tag == 0xFFFE && fmt.len() >= 26 { u16::from_le_bytes([fmt[24], fmt[25]]) } else { tag };
    let ch = u16::from_le_bytes([fmt[2], fmt[3]]) as usize;
    let rate = u32::from_le_bytes(fmt[4..8].try_into().ok()?);
    let bits = u16::from_le_bytes([fmt[14], fmt[15]]) as usize;
    if ch == 0 || rate == 0 || bits == 0 || !bits.is_multiple_of(8) {
        return None;
    }
    let width = bits / 8;
    let sample = |s: &[u8]| -> Option<f32> {
        Some(match (tag, bits) {
            (1, 8) => (s[0] as f32 - 128.) / 128.,
            (1, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.,
            (1, 24) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8388608.,
            (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2147483648.,
            (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            (3, 64) => f64::from_le_bytes(s[..8].try_into().ok()?) as f32,
            _ => return None,
        })
    };
    let mut mono = Vec::with_capacity(data.len() / (width * ch));
    for frame in data.chunks_exact(width * ch) {
        let mut sum = 0.;
        for c in 0..ch {
            sum += sample(&frame[c * width..(c + 1) * width])?;
        }
        mono.push(sum / ch as f32);
    }
    Some((mono, rate))
}

/// wav.ts fileToWav: the file as mono 44.1 kHz, cut at MAX_SECONDS, as a WAV; and how long it is.
pub fn file_to_wav(b: &[u8]) -> Option<(Vec<u8>, f32)> {
    let (mono, rate) = read_wav(b)?;
    let seconds = (mono.len() as f32 / rate as f32).min(MAX_SECONDS);
    // whole samples by integer math: a float ceil turns 8.0000001 into 9
    let n = (((mono.len() as u64 * RATE as u64).div_ceil(rate as u64)) as usize).min((MAX_SECONDS * RATE as f32) as usize).max(1);
    // linear resampling: the sounds are a second or two, the fine kind is not worth a filter
    let out: Vec<f32> = (0..n)
        .map(|i| {
            let pos = i as f64 * rate as f64 / RATE as f64;
            let (a, f) = (pos.floor() as usize, (pos - pos.floor()) as f32);
            let x = mono.get(a).copied().unwrap_or(0.);
            let y = mono.get(a + 1).copied().unwrap_or(x);
            x + (y - x) * f
        })
        .collect();
    Some((encode_wav(&out, RATE), seconds))
}

/// SoundModal.tsx eventLabel: "Hero_Lion.FingerOfDeath" as "FingerOfDeath".
fn event_label(name: &str) -> String {
    if let Some(rest) = name.strip_prefix("Hero_")
        && let Some((who, tail)) = rest.split_once('.')
        && !who.is_empty()
        && who.bytes().all(|c| c.is_ascii_alphabetic())
        && !tail.is_empty()
    {
        return tail.to_string();
    }
    name.to_string()
}

/// The volume slider: 5 to 100 percent in steps of 5.
fn volume_at(x: f32) -> f32 {
    (5 + (x.clamp(0., 1.) * 19.).round() as u32 * 5) as f32 / 100.
}

struct SoundHero {
    id: String,
    hero: String,
    name: String,
    game: bool,
}

struct Edit {
    event: String,
    name: String,
    layer: bool,
}

struct File {
    name: String,
    seconds: f32,
    wav: Arc<Vec<u8>>,
}

pub struct SoundsUi {
    read: bool,
    heroes: Vec<SoundHero>,
    hero_filter: Option<Entity<TextInput>>,
    hero_query: String,
    event_filter: Option<Entity<TextInput>>,
    event_query: String,
    hero: Option<String>,
    /// bumped on every hero open or Back so a late sounds:hero reply cannot land on the wrong view
    hero_req: u64,
    /// event, and how many other events share its game file
    events: Vec<(String, u32)>,
    edits: Vec<Edit>,
    event: Option<String>,
    file: Option<File>,
    layer: bool,
    volume: f32,
    busy: bool,
}

impl Default for SoundsUi {
    fn default() -> Self {
        SoundsUi { read: false, heroes: vec![], hero_filter: None, hero_query: String::new(), event_filter: None, event_query: String::new(), hero: None, hero_req: 0, events: vec![], edits: vec![], event: None, file: None, layer: false, volume: 1., busy: false }
    }
}

impl Shell {
    /// views/catalog/sounds.ts openSounds.
    pub fn open_sounds(&mut self, cx: &mut Context<Self>) {
        self.studio_open(StudioTool::Sounds, cx);
    }

    fn sounds_read(&mut self, cx: &mut Context<Self>) {
        self.studio.sounds.read = true;
        self.call("sounds:heroes", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let mut list: Vec<SoundHero> = v["heroes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|h| SoundHero { id: h["id"].as_str().unwrap_or("").into(), hero: h["hero"].as_str().unwrap_or("").into(), name: h["name"].as_str().unwrap_or("").into(), game: h["game"] == true })
                    .collect();
                // the game's own sounds ahead of the heroes, and the heroes by name
                list.sort_by(|a, b| b.game.cmp(&a.game).then_with(|| if a.game { std::cmp::Ordering::Equal } else { a.name.to_lowercase().cmp(&b.name.to_lowercase()) }));
                this.studio.sounds.heroes = list;
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    pub(super) fn sounds_hero(&mut self, id: String, cx: &mut Context<Self>) {
        self.studio.sounds.hero_req = self.studio.sounds.hero_req.wrapping_add(1);
        let req = self.studio.sounds.hero_req;
        self.call("sounds:hero", vec![json!(id)], cx, move |this, r, cx| match r {
            Ok(v) => {
                let s = &mut this.studio.sounds;
                if s.hero_req != req {
                    return;
                }
                s.hero = Some(id);
                s.events = v["events"].as_array().into_iter().flatten().map(|e| (e["name"].as_str().unwrap_or("").to_string(), e["shares"].as_u64().unwrap_or(0) as u32)).collect();
                s.edits = v["edits"].as_array().into_iter().flatten().map(|e| Edit { event: e["event"].as_str().unwrap_or("").into(), name: e["name"].as_str().unwrap_or("").into(), layer: e["mode"] == "layer" }).collect();
                s.event = None;
                s.event_query.clear();
                if let Some(f) = s.event_filter.clone() {
                    f.update(cx, |i, cx| i.set_text("", cx));
                }
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn sounds_choose(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let p = rfd::FileDialog::new().set_title(L!("Выбрать файл…")).add_filter("WAV", &["wav"]).pick_file()?;
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    Some(match std::fs::read(&p).ok().and_then(|b| file_to_wav(&b)) {
                        Some((wav, seconds)) => Ok(File { name, seconds, wav: Arc::new(wav) }),
                        None => Err(L!("Этот файл не читается как звук")),
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match got {
                    None => {}
                    Some(Err(e)) => this.toast(e, ToastKind::Error, cx),
                    Some(Ok(f)) => this.studio.sounds.file = Some(f),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sounds_install(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.studio.sounds;
        let (Some(hero), Some(event), Some(file)) = (s.hero.clone(), s.event.clone(), s.file.as_ref()) else { return };
        if s.busy {
            return;
        }
        s.busy = true;
        let (mode, volume, name) = (if s.layer { "layer" } else { "replace" }, s.volume, mm_core::js::slice_utf16(&file.name, 200));
        let wav = json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(file.wav.as_slice()) });
        self.call("sounds:add", vec![json!(hero), json!(event), json!(mode), json!(volume), wav, json!(name)], cx, move |this, r, cx| {
            this.studio.sounds.busy = false;
            match r {
                Ok(_) => {
                    this.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                    this.load_library(cx);
                    if this.studio.sounds.hero.as_deref() == Some(hero.as_str()) {
                        this.sounds_hero(hero, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn sounds_remove(&mut self, event: String, cx: &mut Context<Self>) {
        let s = &mut self.studio.sounds;
        let Some(hero) = s.hero.clone() else { return };
        if s.busy {
            return;
        }
        s.busy = true;
        self.call("sounds:remove", vec![json!(hero), json!(event)], cx, move |this, r, cx| {
            this.studio.sounds.busy = false;
            match r {
                Ok(_) => {
                    this.toast(L!("Убрано"), ToastKind::Ok, cx);
                    this.load_library(cx);
                    if this.studio.sounds.hero.as_deref() == Some(hero.as_str()) {
                        this.sounds_hero(hero, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn sounds_filter(&mut self, event: bool, cx: &mut Context<Self>) -> Entity<TextInput> {
        let have = if event { self.studio.sounds.event_filter.clone() } else { self.studio.sounds.hero_filter.clone() };
        if let Some(h) = have {
            return h;
        }
        let input = cx.new(|cx| TextInput::new(L!("Герой, способность или файл"), cx).with_size(13.));
        cx.subscribe(&input, move |this, input, _: &text_input::Changed, cx| {
            let t = input.read(cx).text().to_string();
            if event { this.studio.sounds.event_query = t } else { this.studio.sounds.hero_query = t }
            cx.notify();
        })
        .detach();
        if event { self.studio.sounds.event_filter = Some(input.clone()) } else { self.studio.sounds.hero_filter = Some(input.clone()) }
        input
    }

    fn sounds_heroes(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let filter = self.sounds_filter(false, cx);
        let q = self.studio.sounds.hero_query.trim().to_lowercase();
        let shown: Vec<(String, String, String, bool)> = self.studio.sounds.heroes.iter().filter(|h| q.is_empty() || h.name.to_lowercase().contains(&q) || h.id.contains(&q)).map(|h| (h.id.clone(), h.hero.clone(), h.name.clone(), h.game)).collect();
        let mut wrap = div().flex().flex_wrap().gap(px(8.));
        for (id, hero, name, game) in shown {
            let pic: AnyElement = if game {
                div().size_full().flex().items_center().justify_center().bg(bg_deep()).child(icon("graphic_eq", 26.).text_color(muted())).into_any_element()
            } else {
                let p = self.portrait(&hero, cx);
                crate::cover_of(p, gpui::Corners::all(px(RADIUS_SM)))
            };
            let h = id.clone();
            wrap = wrap.child(
                div()
                    .id(SharedString::from(format!("soundHero-{id}")))
                    .w(px(78.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .child(div().w(px(78.)).h(px(96.)).rounded(px(RADIUS_SM)).overflow_hidden().child(pic))
                    .child(div().w_full().text_center().truncate().text_size(px(TEXT_XS)).child(name))
                    .on_click(cx.listener(move |this, _, _, cx| this.sounds_hero(h.clone(), cx))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().px(px(10.)).py(px(6.)).rounded(px(RADIUS_SM)).border_1().border_color(border()).child(filter))
            .child(div().id("soundHeroes").max_h(px(460.)).overflow_y_scroll().child(wrap))
            .into_any_element()
    }

    fn sounds_one(&mut self, hero: String, cx: &mut Context<Self>) -> AnyElement {
        let filter = self.sounds_filter(true, cx);
        let s = &self.studio.sounds;
        let name = s.heroes.iter().find(|h| h.id == hero).map_or(hero.clone(), |h| h.name.clone());
        let q = s.event_query.trim().to_lowercase();
        let shown: Vec<&(String, u32)> = s.events.iter().filter(|e| q.is_empty() || e.0.to_lowercase().contains(&q)).collect();
        let count = if shown.len() == s.events.len() { s.events.len().to_string() } else { format!("{} / {}", shown.len(), s.events.len()) };
        let has: Vec<&str> = s.edits.iter().map(|e| e.event.as_str()).collect();
        let mut events = div().flex().flex_wrap().gap(px(6.));
        for (i, (e, _)) in shown.iter().enumerate() {
            let on = s.event.as_deref() == Some(e.as_str());
            let (full, mark) = (e.clone(), has.contains(&e.as_str()));
            events = events.child(
                div()
                    .id(SharedString::from(format!("soundEvent{i}")))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .px(px(10.))
                    .py(px(4.))
                    .rounded_full()
                    .border_1()
                    .border_color(if on { primary() } else { border() })
                    .when(on, |d| d.bg(primary_dim()))
                    .text_size(px(TEXT_SM))
                    .cursor_pointer()
                    .hover(|s| s.bg(surface_hover()))
                    .when(mark, |d| d.child(icon("graphic_eq", 14.)))
                    .child(event_label(e))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.studio.sounds.event = Some(full.clone());
                        cx.notify();
                    })),
            );
        }
        let shares = s.event.as_ref().and_then(|ev| s.events.iter().find(|e| &e.0 == ev)).map_or(0, |e| e.1);
        let (layer, volume, busy, ready) = (s.layer, s.volume, s.busy, s.event.is_some() && s.file.is_some());
        let file_label = s.file.as_ref().map(|f| format!("{} · {:.1} {}", f.name, f.seconds, L!("с")));
        let has_file = s.file.is_some();
        let mode_btn = |id: &'static str, label: String, on: bool| btn(id, if on { Btn::Primary } else { Btn::Plain }, Size::Sm, None, label);
        let install = if busy {
            Shell::studio_busy_btn("soundInstallBtn", L!("Собираю…")).into_any_element()
        } else {
            btn("soundInstallBtn", Btn::Primary, Size::Md, Some("download"), L!("Поставить"))
                .when(!ready, |d| d.opacity(0.45))
                .when(ready, |d| d.on_click(cx.listener(|this, _, _, cx| this.sounds_install(cx))))
                .into_any_element()
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(btn("soundBack", Btn::Ghost, Size::Sm, Some("arrow_back"), name).on_click(cx.listener(|this, _, _, cx| {
                let s = &mut this.studio.sounds;
                s.hero_req = s.hero_req.wrapping_add(1);
                s.hero = None;
                s.event = None;
                cx.notify();
            })))
            .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(format!("{} {count}", L!("Звук"))))
            .child(div().px(px(10.)).py(px(6.)).rounded(px(RADIUS_SM)).border_1().border_color(border()).child(filter))
            .child(div().id("soundEvents").max_h(px(180.)).overflow_y_scroll().child(events));
        if shown.is_empty() {
            col = col.child(Shell::studio_note(L!("Ничего не нашлось")));
        }
        if self.studio.sounds.event.is_some() {
            col = col
                .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(L!("Файл")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(btn("soundFileBtn", Btn::Plain, Size::Md, Some("audio_file"), if has_file { L!("Другой файл…") } else { L!("Выбрать файл…") }).on_click(cx.listener(|this, _, _, cx| this.sounds_choose(cx))))
                        .children(file_label.map(|l| div().flex_1().min_w_0().truncate().text_size(px(TEXT_SM)).text_color(muted()).child(l))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(mode_btn("soundReplace", L!("Вместо звука игры"), !layer).on_click(cx.listener(|this, _, _, cx| {
                            this.studio.sounds.layer = false;
                            cx.notify();
                        })))
                        .child(mode_btn("soundLayer", L!("Поверх звука игры"), layer).on_click(cx.listener(|this, _, _, cx| {
                            this.studio.sounds.layer = true;
                            cx.notify();
                        }))),
                )
                .when(!layer && shares > 0, |d| d.child(Shell::studio_note(L!("Этот файл игры звучит ещё в событиях: {0}. Новый звук заменит его и там", shares))))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(format!("{} {}%", L!("Громкость"), (volume * 100.).round() as u32)))
                        .child(self.slider("soundVolume", (volume - 0.05) / 0.95, busy, cx, |this, x, _, cx| {
                            this.studio.sounds.volume = volume_at(x);
                            cx.notify();
                        })),
                );
        }
        col = col.child(Shell::studio_actions().child(install));
        let s = &self.studio.sounds;
        if !s.edits.is_empty() {
            let mut list = div().flex().flex_col().gap(px(6.)).child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(L!("Уже стоят")));
            for (i, e) in s.edits.iter().enumerate() {
                let ev = e.event.clone();
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().flex_1().min_w_0().truncate().text_size(px(TEXT_SM)).child(event_label(&e.event)))
                        .child(div().flex_1().min_w_0().truncate().text_size(px(TEXT_XS)).text_color(muted()).child(format!("{} · {}", e.name, if e.layer { L!("поверх") } else { L!("вместо") })))
                        .child(
                            btn(SharedString::from(format!("soundRemove{i}")), Btn::Ghost, Size::Xs, Some("delete"), String::new())
                                .when(busy, |d| d.opacity(0.45))
                                .on_click(cx.listener(move |this, _, _, cx| this.sounds_remove(ev.clone(), cx))),
                        ),
                );
            }
            col = col.child(list);
        }
        col.into_any_element()
    }

    pub fn studio_sounds_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.sounds.read {
            self.sounds_read(cx);
        }
        let main = match self.studio.sounds.hero.clone() {
            Some(h) => self.sounds_one(h, cx),
            None => self.sounds_heroes(cx),
        };
        div().flex().flex_col().gap(px(13.)).child(main).child(Shell::studio_note(L!("Звук собирает компилятор Valve из Dota 2 Workshop Tools, бесплатного DLC в Steam. Один файл до 30 секунд, громкий приводится к уровню звуков игры."))).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, ch: u16, frames: &[i16]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&ch.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2 * ch as u32).to_le_bytes());
        b.extend_from_slice(&(2 * ch).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(frames.len() as u32 * 2).to_le_bytes());
        for f in frames {
            b.extend_from_slice(&f.to_le_bytes());
        }
        b
    }

    #[test]
    fn a_loud_sound_is_brought_down_to_the_peak() {
        let w = encode_wav(&[1., 0.], RATE);
        assert_eq!(w.len(), 44 + 4);
        assert_eq!(i16::from_le_bytes([w[44], w[45]]), 29163);
        assert_eq!(&w[..4], b"RIFF");
        let quiet = encode_wav(&[0.5, 0.], RATE);
        assert_eq!(i16::from_le_bytes([quiet[44], quiet[45]]), 16384);
    }

    #[test]
    fn a_stereo_file_at_a_lower_rate_becomes_mono_at_44100() {
        // 4 frames of left 1000, right 3000 at 22050 Hz: two times as many mono samples
        let src = wav(22050, 2, &[1000, 3000, 1000, 3000, 1000, 3000, 1000, 3000]);
        let (out, seconds) = file_to_wav(&src).unwrap();
        assert!((seconds - 4. / 22050.).abs() < 1e-9);
        assert_eq!(out.len(), 44 + 2 * 8);
        // the middle of the file is the mean of the two channels
        assert_eq!(i16::from_le_bytes([out[44], out[45]]), 2000);
    }

    #[test]
    fn what_is_not_a_wav_is_not_read() {
        assert!(file_to_wav(b"ID3 an mp3").is_none());
    }

    #[test]
    fn events_lose_the_heros_name() {
        assert_eq!(event_label("Hero_Lion.FingerOfDeath"), "FingerOfDeath");
        assert_eq!(event_label("Ping.Danger"), "Ping.Danger");
    }

    #[test]
    fn the_volume_runs_from_5_to_100_in_fives() {
        assert_eq!(volume_at(0.), 0.05);
        assert_eq!(volume_at(1.), 1.);
        assert_eq!(volume_at(0.5), 0.55);
    }
}
