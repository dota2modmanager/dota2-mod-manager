//! Catalog pictures through mm-core's `PreviewStore` (mirror first, kept on disk), decoded by GPUI.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{Image, ImageFormat};
use mm_core::preview_cache::PreviewStore;

/// At most two clip posters are downloaded and decoded at once.
pub const MAX_POSTER_JOBS: usize = 2;
/// Clips larger than this are skipped instead of fetched for a card poster.
pub const MAX_POSTER_BYTES: usize = 30 * 1024 * 1024;
/// Where in the clip to take the poster frame from, in seconds.
pub const POSTER_AT_SECS: f64 = 1.0;
/// Max poster width in pixels, matching catalog previews (`creator_preview::WIDTH`).
pub const POSTER_WIDTH: u32 = 854;

pub enum Slot {
    Loading,
    Ready(Arc<Image>),
    /// It did not come, and when: a dropped connection is no reason to go without until a restart.
    Missing(Instant),
    /// A clip poster that could not be made; remembered for the session so it is not retried.
    Failed,
}

/// How long a picture stays decoded once it is off the screen. A card's takes half a megabyte, and
/// GPUI keeps every one it ever drew, twice: a look through the catalog held hundreds of megabytes.
const KEEP_DECODED: Duration = Duration::from_secs(60);

/// The pictures drawn: the frame each was last drawn in, and when.
#[derive(Default)]
struct Drawn {
    frame: u64,
    swept: Option<Instant>,
    pictures: HashMap<u64, (Arc<Image>, u64, Instant)>,
}

impl Drawn {
    fn mark(&mut self, image: &Arc<Image>, now: Instant) {
        self.pictures.insert(image.id(), (image.clone(), self.frame, now));
    }

    /// The pictures the last whole frame did not draw and nothing drew for KEEP_DECODED. A window
    /// that stands still draws no frames, so the time alone would take away what is on the screen.
    fn unseen(&mut self, now: Instant) -> Vec<Arc<Image>> {
        self.frame += 1;
        if self.swept.is_some_and(|at| now.duration_since(at) < KEEP_DECODED / 4) {
            return vec![];
        }
        self.swept = Some(now);
        let last = self.frame - 1;
        self.pictures.extract_if(|_, (_, frame, at)| *frame < last && now.duration_since(*at) >= KEEP_DECODED).map(|(_, (image, _, _))| image).collect()
    }
}

thread_local! {
    static DRAWN: std::cell::RefCell<Drawn> = std::cell::RefCell::default();
}

/// A picture goes on the screen in this frame.
pub fn drawn(image: &Arc<Image>) {
    DRAWN.with_borrow_mut(|d| d.mark(image, Instant::now()));
}

/// Called as a frame begins: pictures long off the screen are let go, decoded and in the video
/// memory. Their files stay (`Slot::Ready`), so one that is drawn again is decoded again.
pub fn let_go_unseen(window: &mut gpui::Window, cx: &mut gpui::App) {
    let unseen = DRAWN.with_borrow_mut(|d| d.unseen(Instant::now()));
    if unseen.is_empty() {
        return;
    }
    window.defer(cx, move |window, cx| {
        for image in unseen {
            if let Some(decoded) = image.clone().get_render_image(window, cx) {
                cx.drop_image(decoded, Some(window));
            }
            image.remove_asset(cx);
        }
    });
}

/// Every picture let go, for a window that went to the tray: decoded ones out of both memories, and
/// the files read. What the window draws when it is back is read from the disk again.
#[cfg(windows)]
pub fn let_go_all(slots: &mut HashMap<String, Slot>, window: &mut gpui::Window, cx: &mut gpui::App) {
    let drawn = DRAWN.with_borrow_mut(|d| std::mem::take(&mut d.pictures));
    for (image, _, _) in drawn.into_values() {
        if let Some(decoded) = image.clone().get_render_image(window, cx) {
            cx.drop_image(decoded, Some(window));
        }
        image.remove_asset(cx);
    }
    // one on its way answers into its own place
    slots.retain(|_, s| matches!(s, Slot::Loading));
}

/// How long a picture that did not come is left alone before it is asked for again.
const ASK_AGAIN: Duration = Duration::from_secs(60);

/// What to do about a picture a screen wants to draw.
pub enum Want {
    Draw(Arc<Image>),
    Wait,
    Fetch,
}

/// Whether the picture under `key` is there, on its way, or to be fetched now. One that is fetched
/// again stays `Missing` meanwhile, so its card keeps the glyph and does not blink.
pub fn want(slots: &mut HashMap<String, Slot>, key: &str, now: Instant) -> Want {
    match slots.get_mut(key) {
        Some(Slot::Ready(i)) => return Want::Draw(i.clone()),
        Some(Slot::Loading | Slot::Failed) => return Want::Wait,
        Some(Slot::Missing(since)) => {
            if now.duration_since(*since) < ASK_AGAIN {
                return Want::Wait;
            }
            *since = now;
        }
        None => {
            slots.insert(key.to_string(), Slot::Loading);
        }
    }
    Want::Fetch
}

impl Slot {
    /// A picture waited for, in at last: it fades in where it is drawn.
    pub fn arrived(got: Option<Arc<Image>>) -> Slot {
        let Some(image) = got else { return Slot::Missing(Instant::now()) };
        crate::motion::picture_arrived(image.id());
        Slot::Ready(image)
    }

    /// Like `arrived`, except a failure is remembered for the session (clip posters).
    pub fn arrived_once(got: Option<Arc<Image>>) -> Slot {
        let Some(image) = got else { return Slot::Failed };
        crate::motion::picture_arrived(image.id());
        Slot::Ready(image)
    }
}

/// Bounded queue that runs at most `MAX_POSTER_JOBS` clip downloads/decodes at once.
#[derive(Default)]
pub struct PosterQueue {
    active: usize,
    waiting: VecDeque<(String, String)>,
}

impl PosterQueue {
    pub fn push(&mut self, key: String, url: String) {
        if !self.waiting.iter().any(|(k, _)| k == &key) {
            self.waiting.push_back((key, url));
        }
    }

    pub fn take(&mut self) -> Option<(String, String)> {
        if self.active >= MAX_POSTER_JOBS {
            return None;
        }
        let next = self.waiting.pop_front()?;
        self.active += 1;
        Some(next)
    }

    pub fn finish(&mut self) {
        self.active = self.active.saturating_sub(1);
    }
}

pub struct Previews {
    pub store: Arc<PreviewStore>,
    pub net: Arc<mm_core::net_fetch::Net>,
    pub slots: HashMap<String, Slot>,
    pub posters: PosterQueue,
}

impl Previews {
    pub fn new() -> Self {
        let dir = crate::data::cache_dir().join("previews");
        let _ = std::fs::create_dir_all(&dir);
        let net = Arc::new(mm_core::net_fetch::Net::default());
        Previews {
            store: PreviewStore::new(&dir, Arc::clone(&net), None, None, Box::new(|_| {})),
            net,
            slots: HashMap::new(),
            posters: PosterQueue::default(),
        }
    }
}

/// Encodes a BGRA video frame as an opaque JPEG for the preview cache.
pub fn encode_poster_jpeg(pic: &crate::video::Picture) -> Option<Vec<u8>> {
    let expected = (pic.w as usize).checked_mul(pic.h as usize)?.checked_mul(4)?;
    if pic.w == 0 || pic.h == 0 || pic.bgra.len() != expected {
        return None;
    }
    let mut rgb = Vec::with_capacity((pic.w as usize) * (pic.h as usize) * 3);
    for px in pic.bgra.as_chunks::<4>().0 {
        rgb.push(px[2]);
        rgb.push(px[1]);
        rgb.push(px[0]);
    }
    let img = image::RgbImage::from_raw(pic.w, pic.h, rgb)?;
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86).encode_image(&img).ok()?;
    Some(out)
}

/// Reads a clip poster already saved in `store`, without touching the network or decoder.
pub fn read_poster(store: &PreviewStore, key: &str) -> Option<Arc<Image>> {
    decode(store.read_cached(key)?)
}

/// Downloads a clip (at most 30 MB), grabs one frame around 1 s in (or the first), saves it as
/// a JPEG in `store` beside the other cached pictures, and returns the decoded GPUI image.
pub fn make_poster(
    store: &PreviewStore,
    net: &mm_core::net_fetch::Net,
    dota_path: Option<&str>,
    key: &str,
    url: &str,
) -> Option<Arc<Image>> {
    if let Some(cached) = read_poster(store, key) {
        return Some(cached);
    }
    if !crate::video::has_decoder(dota_path) {
        return None;
    }
    let ext = crate::data::video_ext(url)?;
    let options = mm_core::net_fetch::FetchOptions { small: false, trusted_only: false, headers: vec![], exclude: vec![], log: None };
    let bytes = match net.fetch_mirrored(url, options).and_then(|a| a.bytes_limited(MAX_POSTER_BYTES)) {
        Ok(b) => b,
        Err(e) => {
            log::debug!("poster fetch {url}: {e}");
            return None;
        }
    };
    static N: AtomicU64 = AtomicU64::new(1);
    let path = std::env::temp_dir().join(format!("d2mm-poster-{}-{}.{ext}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    if std::fs::write(&path, &bytes).is_err() {
        return None;
    }
    drop(bytes);
    struct TempFile(std::path::PathBuf);
    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _temp = TempFile(path.clone());
    let lib = crate::video::libav(dota_path).ok();
    let frame = match crate::video::grab_frame(lib, &path, POSTER_AT_SECS, POSTER_WIDTH) {
        Ok(f) => f,
        Err(e) => {
            log::debug!("poster decode {url}: {e}");
            return None;
        }
    };
    let jpeg = encode_poster_jpeg(&frame)?;
    if let Err(e) = store.write_cached(key, &jpeg) {
        log::warn!("poster not kept: {e}");
    }
    decode(mm_core::preview_cache::Picture { bytes: jpeg, kind: "image/jpeg" })
}

/// A picture at a full https URL (e.g. an event reward's preview on the CDN), cached on disk
/// beside the catalog previews so it loads offline on the next visit.
pub fn fetch_url(store: &Arc<PreviewStore>, net: &Arc<mm_core::net_fetch::Net>, url: &str) -> Option<Arc<Image>> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let file = store.file_of(url);
    if let Ok(bytes) = std::fs::read(&file)
        && let Some(kind) = mm_core::preview_cache::picture_type(&bytes)
    {
        return decode(mm_core::preview_cache::Picture { bytes, kind });
    }
    let (status, bytes) = net.direct("GET", url, &[], None, 15_000).ok()?;
    if !(200..300).contains(&status) || bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let kind = mm_core::preview_cache::picture_type(&bytes)?;
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut part = file.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    if std::fs::write(&part, &bytes).is_ok() {
        let _ = std::fs::rename(&part, &file);
    }
    decode(mm_core::preview_cache::Picture { bytes, kind })
}

/// A picture whole, for the mod window.
pub fn fetch_full(store: &Arc<PreviewStore>, rel: &str) -> Option<Arc<Image>> {
    decode(store.get(rel)?)
}

/// A picture at card size: a JPEG the store shrinks once and keeps.
pub fn fetch(store: &Arc<PreviewStore>, rel: &str) -> Option<Arc<Image>> {
    decode(store.get_small(rel, 480)?)
}

fn decode(pic: mm_core::preview_cache::Picture) -> Option<Arc<Image>> {
    let format = match pic.kind {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::Webp,
        _ => return None,
    };
    Some(Arc::new(Image::from_bytes(format, pic.bytes)))
}

/// A picture the core answers as a data URI (game_icons.rs `cached_uri`): item icons and hero
/// portraits out of the game.
pub fn from_data_uri(uri: &str) -> Option<Arc<Image>> {
    use base64::Engine;
    let (head, body) = uri.strip_prefix("data:")?.split_once(',')?;
    let format = match head.split(';').next()? {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::Webp,
        "image/gif" => ImageFormat::Gif,
        _ => return None,
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(body).ok()?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_did_not_come_is_asked_for_again() {
        let mut slots = HashMap::new();
        let start = Instant::now();
        assert!(matches!(want(&mut slots, "a.webp", start), Want::Fetch));
        assert!(matches!(want(&mut slots, "a.webp", start), Want::Wait), "one request at a time");
        slots.insert("a.webp".into(), Slot::Missing(start));
        assert!(matches!(want(&mut slots, "a.webp", start + ASK_AGAIN / 2), Want::Wait), "not on every frame");
        let later = start + ASK_AGAIN;
        assert!(matches!(want(&mut slots, "a.webp", later), Want::Fetch));
        assert!(matches!(slots["a.webp"], Slot::Missing(_)), "the card keeps its glyph while it waits");
        assert!(matches!(want(&mut slots, "a.webp", later), Want::Wait), "one request at a time");
    }

    #[test]
    fn a_picture_is_let_go_a_minute_after_it_left_the_screen() {
        let picture = |n: u8| Arc::new(Image::from_bytes(ImageFormat::Png, vec![n]));
        let (stays, leaves) = (picture(1), picture(2));
        let start = Instant::now();
        let mut d = Drawn::default();
        assert!(d.unseen(start).is_empty());
        d.mark(&stays, start);
        d.mark(&leaves, start);
        // the window stood still for an hour: both are on the screen all that time
        let later = start + Duration::from_secs(3600);
        assert!(d.unseen(later).is_empty(), "the last frame drew both");
        d.mark(&stays, later);
        let next = later + KEEP_DECODED;
        assert_eq!(d.unseen(next).iter().map(|i| i.id()).collect::<Vec<_>>(), [leaves.id()]);
        d.mark(&stays, next);
        assert!(d.unseen(next + KEEP_DECODED).is_empty(), "let go once, and what is drawn stays");
    }

    #[test]
    fn a_data_uri_is_read_by_its_type() {
        assert!(super::from_data_uri("data:image/png;base64,iVBORw0KGgo=").is_some());
        assert!(super::from_data_uri("data:text/plain;base64,aGk=").is_none());
        assert!(super::from_data_uri("mm-icon://x").is_none());
    }

    #[test]
    fn a_poster_failure_is_remembered_for_the_session() {
        let mut slots = HashMap::new();
        let start = Instant::now();
        let key = "clip:https://example.com/a.mp4";
        assert!(matches!(want(&mut slots, key, start), Want::Fetch));
        assert!(matches!(want(&mut slots, key, start), Want::Wait), "one request at a time");
        slots.insert(key.into(), Slot::arrived_once(None));
        assert!(matches!(slots[key], Slot::Failed));
        assert!(matches!(want(&mut slots, key, start + ASK_AGAIN * 100), Want::Wait), "never retried in this session");
    }

    #[test]
    fn poster_queue_runs_at_most_two_at_once_and_deduplicates() {
        let mut q = PosterQueue::default();
        q.push("clip:a".into(), "https://x/a.mp4".into());
        q.push("clip:a".into(), "https://x/a.mp4".into());
        q.push("clip:b".into(), "https://x/b.mp4".into());
        q.push("clip:c".into(), "https://x/c.mp4".into());
        assert_eq!(q.take(), Some(("clip:a".into(), "https://x/a.mp4".into())));
        assert_eq!(q.take(), Some(("clip:b".into(), "https://x/b.mp4".into())));
        assert_eq!(q.take(), None, "capped at two concurrent jobs");
        q.finish();
        assert_eq!(q.take(), Some(("clip:c".into(), "https://x/c.mp4".into())));
        assert_eq!(q.take(), None);
    }

    #[test]
    fn poster_jpeg_keeps_rgb_channels_and_reads_back_from_cache() {
        // BGRA pixel [10, 20, 240, 255] is red (R=240, G=20, B=10)
        let pic = crate::video::Picture { w: 16, h: 16, bgra: [10u8, 20, 240, 255].repeat(16 * 16) };
        let jpeg = encode_poster_jpeg(&pic).expect("jpeg");
        assert_eq!(mm_core::preview_cache::picture_type(&jpeg), Some("image/jpeg"));
        let decoded = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        let px = decoded.get_pixel(8, 8);
        assert!(px[0] > 200 && px[2] < 40, "BGRA converted to RGB: {px:?}");

        let dir = std::env::temp_dir().join(format!("mm-poster-test-{}", std::process::id()));
        let store = PreviewStore::new(&dir, Arc::new(mm_core::net_fetch::Net::default()), None, None, Box::new(|_| {}));
        let key = "clip:https://example.com/a.mp4";
        store.write_cached(key, &jpeg).unwrap();
        assert!(read_poster(&store, key).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
