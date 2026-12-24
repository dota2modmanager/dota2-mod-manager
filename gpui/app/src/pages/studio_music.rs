//! The own music window of the Workshop (renderer/catalog/music/MusicModal.tsx, song.ts,
//! views/catalog/music.ts): the songs, where in the game they play, then the build. Each song added
//! is kept by the core at once (music:keep), the build sends only ids. The web decodes any format
//! with the browser; there is no decoder here, so MP3 and WAV go as they are. A song can be heard
//! before it goes in, from the copy the core kept.

use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::{json, Value};

use super::studio::clock;
use super::widgets::{btn, check_box, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

#[derive(Clone, PartialEq, Debug)]
pub enum Role {
    Calm,
    Fight,
    Roshan,
}

impl Role {
    fn from(s: &str) -> Role {
        match s {
            "fight" => Role::Fight,
            "roshan" => Role::Roshan,
            _ => Role::Calm,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Role::Calm => "calm",
            Role::Fight => "fight",
            Role::Roshan => "roshan",
        }
    }
}

#[derive(Clone)]
pub struct Song {
    /// the core's id once kept; None while still being read
    id: Option<String>,
    name: String,
    seconds: f64,
    role: Role,
    /// the core's copy, for the play button; None while being read, or once it is gone
    file: Option<PathBuf>,
    /// tells a song apart while the list changes under a reply
    token: u64,
}

pub struct MusicUi {
    read: bool,
    /// bumped on each open so a late keep/encode/install reply cannot land on a newer window
    epoch: u64,
    songs: Vec<Song>,
    menu: bool,
    game: bool,
    installed: bool,
    dirty: bool,
    /// songs sent in this batch, for "done of all"
    batch: usize,
    building: bool,
    next: u64,
    /// songs waiting for ffmpeg (token, path), and whether one is being made now
    queue: Vec<(u64, std::path::PathBuf)>,
    encoding: bool,
}

impl Default for MusicUi {
    fn default() -> Self {
        MusicUi { read: false, epoch: 0, songs: vec![], menu: true, game: true, installed: false, dirty: false, batch: 0, building: false, next: 0, queue: vec![], encoding: false }
    }
}

impl MusicUi {
    pub fn reset(&mut self) {
        let epoch = self.epoch.wrapping_add(1);
        *self = Self { epoch, ..Self::default() };
    }
}

/// What the file dialog gave: a song read here, or a path for ffmpeg.
enum Picked {
    Ready(String, f64, String),
    Encode(String, std::path::PathBuf),
}

/// song.ts duration for a WAV: the data's bytes over the byte rate, 0 when the header says nothing.
pub fn wav_seconds(b: &[u8]) -> f64 {
    mm_core::wav_seconds(b)
}

/// Whether raw bytes from an MP3 or WAV file can go straight to music:keep without ffmpeg.
/// Non-16-bit / unsupported-rate WAVs and oversized files go through ffmpeg to match song.ts.
pub fn can_keep_raw(ext: &str, bytes: &[u8]) -> bool {
    (ext == "mp3" || ext == "wav")
        && bytes.len() <= mm_core::MAX_SONG
        && mm_core::song_kind(bytes).is_some()
}

/// MusicModal.tsx `none`: the list leaves nothing the game would play, so Install gives the game's own music back.
pub fn gives_back(songs: &[Song], menu: bool, game: bool) -> bool {
    let calm = songs.iter().filter(|s| s.role == Role::Calm).count();
    !(calm > 0 && (menu || game)) && calm == songs.len()
}

/// views/catalog/music.ts install: the songs the core builds from.
pub fn install_list(songs: &[Song]) -> Value {
    json!(songs.iter().filter_map(|s| s.id.as_ref().map(|id| {
        let mut o = json!({ "id": id, "name": mm_core::js::slice_utf16(&s.name, 200), "role": s.role.name() });
        // seconds is optional: left out when nothing could read it
        if s.seconds > 0. {
            o["seconds"] = json!(s.seconds.round());
        }
        o
    })).collect::<Vec<_>>())
}

/// What the player calls a song of this list.
fn song_tag(token: u64) -> String {
    format!("own-music:{token}")
}

impl Shell {
    /// views/catalog/music.ts openMusic: the songs on now.
    fn studio_music_read(&mut self, cx: &mut Context<Self>) {
        self.studio.music.read = true;
        let epoch = self.studio.music.epoch;
        self.call("music:state", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                if this.studio.music.epoch == epoch {
                    let m = &mut this.studio.music;
                    m.installed = v["installed"] == true;
                    m.menu = v["menu"] != false;
                    m.game = v["game"] != false;
                    m.songs = v["songs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|s| {
                            m.next += 1;
                            Song {
                                id: s["id"].as_str().map(str::to_string),
                                name: s["name"].as_str().unwrap_or("").to_string(),
                                seconds: s["seconds"].as_f64().unwrap_or(0.),
                                role: Role::from(s["role"].as_str().unwrap_or("calm")),
                                file: s["file"].as_str().map(PathBuf::from),
                                token: m.next,
                            }
                        })
                        .collect();
                }
                this.studio.music_state = Some(v);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// music.ts add: the files are picked and read off the window's thread, then each is kept.
    /// Ready MP3 and 16-bit PCM WAV go straight to keep; everything else (FLAC, OGG, M4A, 24-bit/float WAV) goes through ffmpeg.
    fn studio_music_add(&mut self, cx: &mut Context<Self>) {
        if self.studio.music.building || self.studio.music.songs.iter().any(|s| s.id.is_none()) {
            return;
        }
        let epoch = self.studio.music.epoch;
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let files = rfd::FileDialog::new().set_title("MP3, WAV, FLAC, OGG, M4A").add_filter("MP3, WAV, FLAC, OGG, M4A", &["mp3", "wav", "flac", "ogg", "m4a"]).pick_files().unwrap_or_default();
                    files
                        .into_iter()
                        .map(|p| {
                            let name = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let full = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(u64::MAX);
                            if (ext != "mp3" && ext != "wav") || size > mm_core::MAX_SONG as u64 {
                                return Ok(Picked::Encode(name, p));
                            }
                            std::fs::read(&p)
                                .map(|b| {
                                    if can_keep_raw(&ext, &b) {
                                        Picked::Ready(name, wav_seconds(&b), base64::engine::general_purpose::STANDARD.encode(b))
                                    } else {
                                        Picked::Encode(name, p)
                                    }
                                })
                                .map_err(|e| format!("{full}: {e}"))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.studio.music.epoch != epoch || this.studio.music.building {
                    return;
                }
                let ok: Vec<_> = got.into_iter().filter_map(|r| r.map_err(|e| this.toast(e, ToastKind::Error, cx)).ok()).collect();
                let (encode, ready): (Vec<_>, Vec<_>) = ok.into_iter().partition(|p| matches!(p, Picked::Encode(..)));
                this.studio.music.batch = ready.len();
                for p in ready {
                    let Picked::Ready(name, seconds, b64) = p else { continue };
                    let m = &mut this.studio.music;
                    m.next += 1;
                    let token = m.next;
                    m.songs.push(Song { id: None, name, seconds, role: Role::Calm, file: None, token });
                    m.dirty = true;
                    this.studio_music_keep(token, json!({ "$b64": b64 }), false, cx);
                }
                if !encode.is_empty() {
                    let paths: Vec<_> = encode.into_iter().filter_map(|p| if let Picked::Encode(n, p) = p { Some((n, p)) } else { None }).collect();
                    // asked first, so a no leaves no song waiting for ever
                    this.with_ffmpeg(cx, Box::new(move |this, cx| {
                        if this.studio.music.epoch != epoch {
                            return;
                        }
                        let m = &mut this.studio.music;
                        m.batch += paths.len();
                        for (name, path) in paths {
                            m.next += 1;
                            let token = m.next;
                            m.songs.push(Song { id: None, name, seconds: 0., role: Role::Calm, file: None, token });
                            m.queue.push((token, path));
                            m.dirty = true;
                        }
                        this.studio_music_next(cx);
                    }));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// music:keep for the song of `token`; `chain` goes on to the next song waiting for ffmpeg.
    fn studio_music_keep(&mut self, token: u64, bytes: Value, chain: bool, cx: &mut Context<Self>) {
        let epoch = self.studio.music.epoch;
        self.call("music:keep", vec![bytes], cx, move |this, r, cx| {
            let m = &mut this.studio.music;
            if m.epoch != epoch {
                return;
            }
            match r {
                Ok(v) => {
                    if let Some(s) = m.songs.iter_mut().find(|s| s.token == token) {
                        s.id = v["id"].as_str().map(str::to_string);
                        s.file = v["file"].as_str().map(PathBuf::from);
                    }
                }
                Err(e) => {
                    // a song that could not be read leaves the list
                    m.songs.retain(|s| s.token != token);
                    this.toast(e, ToastKind::Error, cx);
                }
            }
            if chain {
                this.studio.music.encoding = false;
                this.studio_music_next(cx);
            }
        });
    }

    /// song.ts songBytes, by ffmpeg: the next waiting song to a WAV, then kept like any other.
    fn studio_music_next(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.studio.music;
        if m.encoding || m.queue.is_empty() {
            return;
        }
        let epoch = m.epoch;
        let (token, path) = m.queue.remove(0);
        m.encoding = true;
        self.call("media:song", vec![json!(path.to_string_lossy())], cx, move |this, r, cx| {
            if this.studio.music.epoch != epoch {
                return;
            }
            match r {
                Ok(v) => {
                    if let Some(s) = this.studio.music.songs.iter_mut().find(|s| s.token == token) {
                        s.seconds = v["seconds"].as_f64().unwrap_or(0.);
                        this.studio_music_keep(token, v["wav"].clone(), true, cx);
                    } else {
                        // removed while ffmpeg was running: skip keep and move to the next song
                        this.studio.music.encoding = false;
                        this.studio_music_next(cx);
                    }
                }
                Err(e) => {
                    let m = &mut this.studio.music;
                    m.songs.retain(|s| s.token != token);
                    m.encoding = false;
                    this.toast(e, ToastKind::Error, cx);
                    this.studio_music_next(cx);
                }
            }
        });
        cx.notify();
    }

    fn studio_music_install(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.studio.music;
        if m.building || m.songs.iter().any(|s| s.id.is_none()) {
            return;
        }
        let epoch = m.epoch;
        m.building = true;
        let (list, menu, game) = (install_list(&m.songs), m.menu, m.game);
        let n = list.as_array().map_or(0, Vec::len);
        self.call("music:install", vec![list, json!(menu), json!(game)], cx, move |this, r, cx| {
            if this.studio.music.epoch == epoch {
                this.studio.music.building = false;
            }
            match r {
                Ok(v) => {
                    let on = !v["record"].is_null();
                    this.toast(if on { L!("Собрано и стоит в «Моих модах»") } else { L!("Музыка как в игре") }, ToastKind::Ok, cx);
                    if this.studio.music.epoch == epoch {
                        this.studio.music.installed = on;
                        this.studio.music.dirty = false;
                    }
                    this.studio.music_state = Some(json!({ "installed": on, "songs": vec![Value::Null; if on { n } else { 0 }] }));
                    this.load_library(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
        cx.notify();
    }

    /// The play button of a song: heard from the core's copy, a second press stops it.
    fn studio_music_play(&mut self, token: u64, cx: &mut Context<Self>) {
        let tag = song_tag(token);
        if crate::sound::playing_tag().as_deref() == Some(tag.as_str()) {
            crate::sound::stop();
            cx.notify();
            return;
        }
        let Some(file) = self.studio.music.songs.iter().find(|s| s.token == token).and_then(|s| s.file.clone()) else { return };
        if let Err(e) = crate::sound::play_file(&tag, &file) {
            self.toast(e, ToastKind::Error, cx);
            return;
        }
        cx.notify();
        // nothing tells the window that a song ended, so its button is drawn again when it has
        cx.spawn(async move |this, cx| {
            while crate::sound::playing_tag().as_deref() == Some(tag.as_str()) {
                cx.background_executor().timer(Duration::from_millis(500)).await;
            }
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn studio_music_row(&mut self, i: usize, s: &Song, cx: &mut Context<Self>) -> AnyElement {
        // workshop-windows.css .music-fight.on (#ffb4a2 / #e5533d) and .music-fight.roshan.on (#c9b8ff / #8a63ff)
        let role_btn = |id: String, ic: &'static str, label: String, on: bool, role: Role, cx: &mut Context<Self>| {
            let roshan = role == Role::Roshan;
            let to = if on { Role::Calm } else { role };
            let (fg, brd, bg) = if !on {
                (faint(), border(), gpui::rgba(0))
            } else if roshan {
                (gpui::rgb(0xc9b8ff), mix(gpui::rgb(0x8a63ff), 0.60, border()), alpha(gpui::rgb(0x8a63ff), 0.16))
            } else {
                (gpui::rgb(0xffb4a2), mix(gpui::rgb(0xe5533d), 0.60, border()), alpha(gpui::rgb(0xe5533d), 0.14))
            };
            div()
                .id(SharedString::from(id))
                .py(px(2.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded_full()
                .border_1()
                .border_color(brd)
                .bg(bg)
                .text_size(px(TEXT_XS))
                .text_color(fg)
                .cursor_pointer()
                .when(!on, |d| d.hover(|s| s.text_color(text())).lit(gpui::rgba(0), Some(border_strong())))
                .child(icon(ic, 13.))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.studio.music.building && let Some(s) = this.studio.music.songs.get_mut(i) {
                        s.role = to.clone();
                        this.studio.music.dirty = true;
                    }
                    cx.notify();
                }))
        };
        let token = s.token;
        let heard = crate::sound::playing_tag().as_deref() == Some(song_tag(token).as_str());
        let ready = s.file.is_some();
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(4.))
            .px(px(8.))
            .rounded(px(RADIUS_SM))
            .bg(surface())
            .border_1()
            .border_color(border())
            .child(
                div()
                    .id(SharedString::from(format!("musicPlay{i}")))
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_color(if heard { primary() } else { muted() })
                    .when(!ready, |d| d.opacity(0.45))
                    .when(ready, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.text_color(text())).lit(surface_hover(), None)
                            .tooltip(super::presets::tip(if heard { L!("Остановить") } else { L!("Слушать") }))
                            .on_click(cx.listener(move |this, _, _, cx| this.studio_music_play(token, cx)))
                    })
                    .child(icon(if heard { "stop" } else { "play_arrow" }, 18.)),
            )
            .child(div().flex_1().min_w_0().truncate().text_size(px(TEXT_SM)).font_weight(FontWeight::MEDIUM).child(s.name.clone()))
            .child(role_btn(format!("musicFight{i}"), "swords", L!("Для драк"), s.role == Role::Fight, Role::Fight, cx))
            .child(role_btn(format!("musicRoshan{i}"), "pets", L!("Для Рошана"), s.role == Role::Roshan, Role::Roshan, cx))
            .child(div().w(px(36.)).text_right().text_size(px(TEXT_XS)).text_color(muted()).child(if s.id.is_some() { clock(s.seconds) } else { String::new() }).when(s.id.is_none(), |d| d.child(icon("progress_activity", 14.))))
            .child(
                div()
                    .id(SharedString::from(format!("musicRemove{i}")))
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_color(muted())
                    .cursor_pointer()
                    .hover(|s| s.text_color(text())).lit(surface(), None)
                    .child(icon("close", 16.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.studio.music.building && i < this.studio.music.songs.len() {
                            let token = this.studio.music.songs.remove(i).token;
                            this.studio.music.queue.retain(|(t, _)| *t != token);
                            if crate::sound::playing_tag() == Some(song_tag(token)) {
                                crate::sound::stop();
                            }
                            this.studio.music.dirty = true;
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// MusicModal: the add button, the list, the two places and the build.
    pub fn studio_music_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.music.read {
            self.studio_music_read(cx);
        }
        let songs = self.studio.music.songs.clone();
        let (menu, game, installed, dirty, building) = (self.studio.music.menu, self.studio.music.game, self.studio.music.installed, self.studio.music.dirty, self.studio.music.building);
        let pending = songs.iter().filter(|s| s.id.is_none()).count();
        let total: f64 = songs.iter().map(|s| s.seconds).sum();
        let none = gives_back(&songs, menu, game);
        let mut list = div().id("musicList").flex().flex_col().gap(px(4.)).max_h(px(300.)).overflow_y_scroll();
        for (i, s) in songs.iter().enumerate() {
            list = list.child(self.studio_music_row(i, s, cx));
        }
        if songs.is_empty() {
            list = list.child(
                div().flex().items_center().justify_center().gap(px(8.)).p(px(16.)).text_size(px(TEXT_SM)).text_color(faint()).child(icon("library_music", 20.)).child(L!("Пока пусто: добавь MP3, WAV, FLAC или OGG")),
            );
        }
        let place = |id: &'static str, label: String, on: bool, set: fn(&mut Shell, bool), cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(TEXT_SM))
                .cursor_pointer()
                .child(check_box(on, false))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.studio.music.building {
                        set(this, !on);
                        this.studio.music.dirty = true;
                    }
                    cx.notify();
                }))
        };
        let install = if building || pending > 0 {
            let label = if building { L!("Собираю музыку…") } else { L!("Готовлю песни… {0} из {1}", self.studio.music.batch - pending.min(self.studio.music.batch), self.studio.music.batch) };
            Shell::studio_busy_btn("musicInstallBtn", label).into_any_element()
        } else {
            let label = if none && installed { L!("Вернуть музыку игры") } else if installed { L!("Обновить") } else { L!("Поставить") };
            btn("musicInstallBtn", Btn::Primary, Size::Md, Some(if none && installed { "music_off" } else { "download" }), label)
                .when(!dirty, |d| d.opacity(0.45))
                .when(dirty, |d| d.on_click(cx.listener(|this, _, _, cx| this.studio_music_install(cx))))
                .into_any_element()
        };
        let total_clock = clock(total);
        let summary = if total_clock.is_empty() {
            L!("Песен: {0}", songs.len())
        } else {
            format!("{} · {total_clock}", L!("Песен: {0}", songs.len()))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(13.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        btn("musicAddBtn", Btn::Plain, Size::Md, Some("library_add"), L!("Добавить песни…"))
                            .when(building || pending > 0, |d| d.opacity(0.45))
                            .on_click(cx.listener(|this, _, _, cx| this.studio_music_add(cx))),
                    )
                    .when(!songs.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(summary))),
            )
            .child(list)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(16.))
                    .child(place("musicMenu", L!("В главном меню"), menu, |this, v| this.studio.music.menu = v, cx))
                    .child(place("musicGame", L!("В матче, в спокойные минуты"), game, |this, v| this.studio.music.game = v, cx)),
            )
            .child(Shell::studio_actions().child(install))
            .child(Shell::studio_note(L!("Дота сама понимает, когда началась драка, и переключает музыку: песни с пометкой «Для драк» играют в драках, «Для Рошана» — пока бьют Рошана, остальные в меню и в спокойные минуты матча. Без таких песен драки и Рошан звучат как в игре. Песню игра выбирает случайно, в любом музыкальном наборе. Сборка идёт через компилятор Valve и для десятка песен занимает минуту-другую.")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: Option<&str>, role: Role) -> Song {
        Song { id: id.map(str::to_string), name: "a".into(), seconds: 90.4, role, file: None, token: 1 }
    }

    fn wav(rate: u32, data: usize) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&[1, 0, 2, 0]);
        b.extend_from_slice(&44100u32.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&[4, 0, 16, 0]);
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data as u32).to_le_bytes());
        b.extend(vec![0u8; data]);
        b
    }

    #[test]
    fn wav_length_is_the_data_over_the_byte_rate() {
        assert_eq!(wav_seconds(&wav(176400, 176400 * 3)), 3.);
        assert_eq!(wav_seconds(b"ID3 not a wav"), 0.);
    }

    #[test]
    fn non_16bit_wav_goes_through_ffmpeg() {
        let mut w24 = wav(176400, 16);
        w24[34..36].copy_from_slice(&24u16.to_le_bytes());
        assert!(!can_keep_raw("wav", &w24));
        assert!(can_keep_raw("wav", &wav(176400, 16)));
        assert!(can_keep_raw("mp3", b"ID3\x04\x00\x00\x00\x00"));
        assert!(!can_keep_raw("flac", b"fLaC"));
    }

    #[test]
    fn only_calm_songs_in_no_place_give_the_game_back() {
        assert!(gives_back(&[], true, true));
        assert!(gives_back(&[song(None, Role::Calm)], false, false));
        assert!(!gives_back(&[song(None, Role::Calm)], true, false));
        assert!(!gives_back(&[song(None, Role::Fight)], false, false));
    }

    #[test]
    fn the_build_list_names_kept_songs_with_whole_seconds() {
        let l = install_list(&[song(Some("ab"), Role::Roshan), song(None, Role::Calm)]);
        assert_eq!(l, json!([{ "id": "ab", "name": "a", "seconds": 90.0, "role": "roshan" }]));
        let l = install_list(&[song(Some("cd"), Role::Calm)].map(|mut s| { s.seconds = 0.; s }));
        assert_eq!(l, json!([{ "id": "cd", "name": "a", "role": "calm" }]));
    }
}
