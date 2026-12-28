//! A clip played inside the window, with no player of the system's and no codec of ours: the
//! FFmpeg 4.x libraries every Dota carries (game/bin/win64/libavcodec-58.dll and its three
//! neighbours) are loaded at run time, and the clip is decoded on a thread of its own. They decode
//! HEVC, VP8, VP9 and GIF. Their H.264 opens for the game alone, so on Windows a clip they turn down
//! goes to the system instead (video/system.rs).
//!
//! Only the start of each FFmpeg struct is written out below, by the 4.4 headers (libavformat 58.76,
//! libavcodec 58.134, libavutil 56.70, libswscale 5.9). Any 4.x build of the same majors shares
//! them; a library of another major is not used at all. `layout_tests` pins every offset.
//!
//! The frames come out as BGRA, as GPUI wants them, scaled to the size they are shown at. The
//! thread keeps time itself, by the clip's own stamps, so the picture does not drift, and holds one
//! finished frame at most: a window that is slow only skips frames.

use std::ffi::{c_char, c_int, c_void, CString};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use libloading::Library;

#[cfg(windows)]
mod system;

/// The widest picture asked of the decoder, whatever the clip is.
pub const MAX_WIDTH: u32 = 1280;

const AVMEDIA_TYPE_VIDEO: c_int = 0;
const AV_PIX_FMT_BGRA: c_int = 28;
const SWS_BILINEAR: c_int = 2;
const AVSEEK_FLAG_BACKWARD: c_int = 1;
const AV_NOPTS_VALUE: i64 = i64::MIN;
const AV_LOG_QUIET: c_int = -8;
const AVERROR_EOF: c_int = -541_478_725; // FFERRTAG('E','O','F',' ')
const AVERROR_EAGAIN: c_int = -11; // AVERROR(EAGAIN) with POSIX numbering, which FFmpeg uses on Windows too

/// libavformat's `AVFormatContext`, up to `streams` (4.4, x86-64).
#[repr(C)]
pub struct AvFormatContext {
    av_class: *const c_void,
    iformat: *const c_void,
    oformat: *const c_void,
    priv_data: *mut c_void,
    pb: *mut c_void,
    ctx_flags: c_int,
    nb_streams: u32,
    streams: *mut *mut AvStream,
}

/// `AVStream` up to `codecpar`; the 4.4 layout with `codec` still in it (FF_API_LAVF_AVCTX).
#[repr(C)]
pub struct AvStream {
    index: c_int,
    id: c_int,
    codec: *mut c_void,
    priv_data: *mut c_void,
    time_base: [c_int; 2],
    start_time: i64,
    duration: i64,
    nb_frames: i64,
    disposition: c_int,
    discard: c_int,
    sample_aspect_ratio: [c_int; 2],
    metadata: *mut c_void,
    avg_frame_rate: [c_int; 2],
    /// an `AVPacket` (88 bytes in 4.4)
    attached_pic: [u8; 88],
    side_data: *mut c_void,
    nb_side_data: c_int,
    event_flags: c_int,
    r_frame_rate: [c_int; 2],
    recommended_encoder_configuration: *mut c_char,
    codecpar: *mut AvCodecParameters,
}

/// `AVCodecParameters` up to `height`.
#[repr(C)]
pub struct AvCodecParameters {
    codec_type: c_int,
    codec_id: c_int,
    codec_tag: u32,
    extradata: *mut u8,
    extradata_size: c_int,
    format: c_int,
    bit_rate: i64,
    bits_per_coded_sample: c_int,
    bits_per_raw_sample: c_int,
    profile: c_int,
    level: c_int,
    width: c_int,
    height: c_int,
}

/// `AVFrame` up to `pts`.
#[repr(C)]
pub struct AvFrame {
    data: [*mut u8; 8],
    linesize: [c_int; 8],
    extended_data: *mut *mut u8,
    width: c_int,
    height: c_int,
    nb_samples: c_int,
    format: c_int,
    key_frame: c_int,
    pict_type: c_int,
    sample_aspect_ratio: [c_int; 2],
    pts: i64,
}

/// The four libraries and the few calls into them that the player makes.
pub struct Libav {
    _libs: Vec<Library>,
    avformat_open_input: unsafe extern "C" fn(*mut *mut AvFormatContext, *const c_char, *const c_void, *mut *mut c_void) -> c_int,
    avformat_find_stream_info: unsafe extern "C" fn(*mut AvFormatContext, *mut *mut c_void) -> c_int,
    av_find_best_stream: unsafe extern "C" fn(*mut AvFormatContext, c_int, c_int, c_int, *mut *const c_void, c_int) -> c_int,
    av_read_frame: unsafe extern "C" fn(*mut AvFormatContext, *mut c_void) -> c_int,
    av_seek_frame: unsafe extern "C" fn(*mut AvFormatContext, c_int, i64, c_int) -> c_int,
    avformat_close_input: unsafe extern "C" fn(*mut *mut AvFormatContext),
    avcodec_alloc_context3: unsafe extern "C" fn(*const c_void) -> *mut c_void,
    avcodec_parameters_to_context: unsafe extern "C" fn(*mut c_void, *const AvCodecParameters) -> c_int,
    avcodec_open2: unsafe extern "C" fn(*mut c_void, *const c_void, *mut *mut c_void) -> c_int,
    avcodec_send_packet: unsafe extern "C" fn(*mut c_void, *const c_void) -> c_int,
    avcodec_receive_frame: unsafe extern "C" fn(*mut c_void, *mut AvFrame) -> c_int,
    avcodec_flush_buffers: unsafe extern "C" fn(*mut c_void),
    avcodec_free_context: unsafe extern "C" fn(*mut *mut c_void),
    av_packet_alloc: unsafe extern "C" fn() -> *mut c_void,
    av_packet_unref: unsafe extern "C" fn(*mut c_void),
    av_packet_free: unsafe extern "C" fn(*mut *mut c_void),
    av_frame_alloc: unsafe extern "C" fn() -> *mut AvFrame,
    av_frame_free: unsafe extern "C" fn(*mut *mut AvFrame),
    sws_get_context: unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int, c_int, c_int, *mut c_void, *mut c_void, *const f64) -> *mut c_void,
    sws_scale: unsafe extern "C" fn(*mut c_void, *const *const u8, *const c_int, c_int, c_int, *const *mut u8, *const c_int) -> c_int,
    sws_free_context: unsafe extern "C" fn(*mut c_void),
}

#[cfg(windows)]
const NAMES: [&str; 4] = ["libavutil-56.dll", "libswscale-5.dll", "libavcodec-58.dll", "libavformat-58.dll"];
#[cfg(not(windows))]
const NAMES: [&str; 4] = ["libavutil.so.56", "libswscale.so.5", "libavcodec.so.58", "libavformat.so.58"];

/// Where the game keeps its libraries. The folder the manager knows the game by is the `game`
/// folder itself (settings dotaGamePath), but the Dota root is taken as well.
fn game_bin(game: &Path) -> PathBuf {
    let game = if game.file_name().is_some_and(|n| n.eq_ignore_ascii_case("game")) { game.to_path_buf() } else { game.join("game") };
    game.join("bin").join(if cfg!(windows) { "win64" } else { "linuxsteamrt64" })
}

/// Opens one library by its full path (or by its bare name, for the system's), with its own folder
/// searched for what it needs.
fn open_lib(path: &Path) -> Result<Library, String> {
    #[cfg(windows)]
    let lib = unsafe { libloading::os::windows::Library::load_with_flags(path, 0x8 /* LOAD_WITH_ALTERED_SEARCH_PATH */) }.map(Library::from);
    #[cfg(not(windows))]
    let lib = unsafe { Library::new(path) };
    lib.map_err(|e| format!("{}: {e}", path.display()))
}

impl Libav {
    /// The game's own copies first, then (anywhere but Windows) the system's.
    pub fn load(game: Option<&Path>) -> Result<Libav, String> {
        let of_game = game.map(game_bin).map(|dir| NAMES.map(|n| dir.join(n)));
        let of_system = (!cfg!(windows)).then(|| NAMES.map(PathBuf::from));
        let mut why = String::from("no game folder");
        for paths in of_game.iter().chain(&of_system) {
            match Libav::from_paths(paths) {
                Ok(l) => return Ok(l),
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    /// Loads the four and checks their majors against the layouts above.
    pub fn from_paths(paths: &[PathBuf; 4]) -> Result<Libav, String> {
        let libs = paths.iter().map(|p| open_lib(p)).collect::<Result<Vec<_>, _>>()?;
        unsafe {
            let version = |lib: &Library, name: &[u8]| -> Result<u32, String> {
                let f: libloading::Symbol<unsafe extern "C" fn() -> u32> = lib.get(name).map_err(|e| e.to_string())?;
                Ok(f() >> 16)
            };
            for (lib, name, major) in [
                (&libs[0], &b"avutil_version\0"[..], 56),
                (&libs[1], &b"swscale_version\0"[..], 5),
                (&libs[2], &b"avcodec_version\0"[..], 58),
                (&libs[3], &b"avformat_version\0"[..], 58),
            ] {
                let got = version(lib, name)?;
                if got != major {
                    return Err(format!("{} is major {got}, not {major}", String::from_utf8_lossy(&name[..name.len() - 1])));
                }
            }
            macro_rules! sym {
                ($lib:expr, $name:literal) => {
                    *$lib.get(concat!($name, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $name))?
                };
            }
            let (util, scale, codec, format) = (&libs[0], &libs[1], &libs[2], &libs[3]);
            let log: unsafe extern "C" fn(c_int) = sym!(util, "av_log_set_level");
            log(AV_LOG_QUIET);
            Ok(Libav {
                avformat_open_input: sym!(format, "avformat_open_input"),
                avformat_find_stream_info: sym!(format, "avformat_find_stream_info"),
                av_find_best_stream: sym!(format, "av_find_best_stream"),
                av_read_frame: sym!(format, "av_read_frame"),
                av_seek_frame: sym!(format, "av_seek_frame"),
                avformat_close_input: sym!(format, "avformat_close_input"),
                avcodec_alloc_context3: sym!(codec, "avcodec_alloc_context3"),
                avcodec_parameters_to_context: sym!(codec, "avcodec_parameters_to_context"),
                avcodec_open2: sym!(codec, "avcodec_open2"),
                avcodec_send_packet: sym!(codec, "avcodec_send_packet"),
                avcodec_receive_frame: sym!(codec, "avcodec_receive_frame"),
                avcodec_flush_buffers: sym!(codec, "avcodec_flush_buffers"),
                avcodec_free_context: sym!(codec, "avcodec_free_context"),
                av_packet_alloc: sym!(codec, "av_packet_alloc"),
                av_packet_unref: sym!(codec, "av_packet_unref"),
                av_packet_free: sym!(codec, "av_packet_free"),
                av_frame_alloc: sym!(util, "av_frame_alloc"),
                av_frame_free: sym!(util, "av_frame_free"),
                sws_get_context: sym!(scale, "sws_getContext"),
                sws_scale: sym!(scale, "sws_scale"),
                sws_free_context: sym!(scale, "sws_freeContext"),
                _libs: libs,
            })
        }
    }
}

/// The libraries, loaded once once a working game or system path is known. A failure on `None`
/// (before settings load) does not block a later load with the real game path.
pub fn libav(game: Option<&str>) -> Result<&'static Libav, String> {
    static LIBAV: OnceLock<Libav> = OnceLock::new();
    if let Some(lib) = LIBAV.get() {
        return Ok(lib);
    }
    static TRIED: Mutex<Option<Option<String>>> = Mutex::new(None);
    let wanted = game.map(str::to_string);
    if TRIED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() == Some(&wanted) {
        return Err("no decoder".into());
    }
    match Libav::load(game.map(Path::new)) {
        Ok(lib) => Ok(LIBAV.get_or_init(|| lib)),
        Err(e) => {
            *TRIED.lock().unwrap_or_else(|e| e.into_inner()) = Some(wanted);
            Err(e)
        }
    }
}

/// Whether either the game's libav or the platform decoder can be loaded on this machine.
pub fn has_decoder(game: Option<&str>) -> bool {
    #[cfg(windows)]
    let platform = system::available;
    #[cfg(not(windows))]
    let platform = || false;
    libav(game).is_ok() || platform()
}

/// Decodes one still frame around `at_secs` (or the first frame of a shorter clip), scaled down to
/// at most `max_w` wide. Runs synchronously on the caller's thread without real-time pacing.
pub fn grab_frame(lib: Option<&'static Libav>, path: &Path, at_secs: f64, max_w: u32) -> Result<Picture, String> {
    let max_w = max_w.clamp(64, MAX_WIDTH);
    let at_secs = if at_secs.is_finite() { at_secs.max(0.) } else { 0. };
    let done = lib.map_or(Err("no decoder".into()), |lib| grab_libav(lib, path, at_secs, max_w));
    #[cfg(windows)]
    let done = done.or_else(|e| system::grab(path, at_secs, max_w).map_err(|own| format!("{e}; the system: {own}")));
    done
}

// the pointers are into libraries that are never unloaded, and nothing in it is mutated
unsafe impl Send for Libav {}
unsafe impl Sync for Libav {}

/// One decoded picture: BGRA rows, `w * 4` bytes each.
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// counts the pictures put in `frame`
    made: AtomicU64,
    frame: Mutex<Option<Picture>>,
    failed: Mutex<Option<String>>,
    paused: AtomicBool,
    /// where to go on from, in seconds from the clip's start
    seek: Mutex<Option<f64>>,
    /// the place of the newest picture and the clip's length, seconds as bits
    at: AtomicU64,
    length: AtomicU64,
}

/// A clip playing on its thread. Dropping it stops the thread and frees everything it opened.
pub struct Player {
    shared: Arc<Shared>,
    seen: u64,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    /// Starts the clip at `path`, looping, scaled down to `max_w` wide at most. Without the game's
    /// libraries there is still the system.
    pub fn start(lib: Option<&'static Libav>, path: &Path, max_w: u32) -> Player {
        let shared = Arc::new(Shared::default());
        let (s, p) = (shared.clone(), path.to_path_buf());
        let thread = std::thread::Builder::new().name("clip".into()).spawn(move || {
            let max_w = max_w.clamp(64, MAX_WIDTH);
            let done = lib.map_or(Err("no decoder".into()), |lib| run(lib, &p, max_w, &s));
            #[cfg(windows)]
            let done = done.or_else(|e| match s.made.load(Ordering::Relaxed) {
                0 => system::run(&p, max_w, &s).map_err(|own| format!("{e}; the system: {own}")),
                _ => Err(e),
            });
            if let Err(e) = done {
                *s.failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
            }
        });
        let thread = match thread {
            Ok(t) => Some(t),
            Err(e) => {
                *shared.failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
                None
            }
        };
        Player { shared, seen: 0, thread }
    }

    /// The newest picture, if there is one the caller has not taken yet.
    pub fn take(&mut self) -> Option<Picture> {
        let made = self.shared.made.load(Ordering::Acquire);
        if made == self.seen {
            return None;
        }
        self.seen = made;
        self.shared.frame.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    pub fn pause(&self, on: bool) {
        self.shared.paused.store(on, Ordering::Release);
    }

    /// Goes on from `to` seconds; paused, it shows the picture there and waits.
    pub fn seek(&self, to: f64) {
        *self.shared.seek.lock().unwrap_or_else(|e| e.into_inner()) = Some(to.max(0.));
    }

    /// Where the picture is, in seconds.
    pub fn at(&self) -> f64 {
        f64::from_bits(self.shared.at.load(Ordering::Relaxed))
    }

    /// In seconds; 0 when the file does not say.
    pub fn length(&self) -> f64 {
        f64::from_bits(self.shared.length.load(Ordering::Relaxed))
    }

    /// Why it stopped, if it did.
    pub fn failure(&self) -> Option<String> {
        self.shared.failed.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether the thread is still going.
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Everything the thread opened, closed in its own drop whichever way the loop ends.
struct Open<'a> {
    lib: &'a Libav,
    fmt: *mut AvFormatContext,
    codec: *mut c_void,
    packet: *mut c_void,
    frame: *mut AvFrame,
    sws: *mut c_void,
    sws_key: (c_int, c_int, c_int, c_int, c_int),
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        unsafe {
            if !self.sws.is_null() {
                (self.lib.sws_free_context)(self.sws);
            }
            if !self.frame.is_null() {
                (self.lib.av_frame_free)(&mut self.frame);
            }
            if !self.packet.is_null() {
                (self.lib.av_packet_free)(&mut self.packet);
            }
            if !self.codec.is_null() {
                (self.lib.avcodec_free_context)(&mut self.codec);
            }
            if !self.fmt.is_null() {
                (self.lib.avformat_close_input)(&mut self.fmt);
            }
        }
    }
}

/// Sleeps until `at`, in short steps so that a stop is heard; false when it was.
fn wait_until(at: Instant, stop: &AtomicBool) -> bool {
    loop {
        if stop.load(Ordering::Acquire) {
            return false;
        }
        let now = Instant::now();
        if now >= at {
            return true;
        }
        std::thread::sleep((at - now).min(Duration::from_millis(15)));
    }
}

fn run(lib: &Libav, path: &Path, max_w: u32, shared: &Shared) -> Result<(), String> {
    let url = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let mut o = Open { lib, fmt: null_mut(), codec: null_mut(), packet: null_mut(), frame: null_mut(), sws: null_mut(), sws_key: (0, 0, 0, 0, 0) };
    unsafe {
        if (lib.avformat_open_input)(&mut o.fmt, url.as_ptr(), std::ptr::null(), null_mut()) < 0 {
            return Err("the clip cannot be opened".into());
        }
        if (lib.avformat_find_stream_info)(o.fmt, null_mut()) < 0 {
            return Err("the clip has no streams".into());
        }
        let fmt = o.fmt;
        if fmt.is_null() {
            return Err("the clip has no streams".into());
        }
        let streams = (*fmt).streams;
        if streams.is_null() {
            return Err("the clip has no streams".into());
        }
        let mut decoder: *const c_void = std::ptr::null();
        let ix = (lib.av_find_best_stream)(o.fmt, AVMEDIA_TYPE_VIDEO, -1, -1, &mut decoder, 0);
        if ix < 0 || decoder.is_null() || ix as u32 >= (*fmt).nb_streams {
            return Err("the clip has no picture this build can decode".into());
        }
        let stream = *streams.add(ix as usize);
        if stream.is_null() {
            return Err("the clip has no picture this build can decode".into());
        }
        let stream = &*stream;
        let par = stream.codecpar;
        if par.is_null() || (*par).codec_type != AVMEDIA_TYPE_VIDEO {
            return Err("the stream is not a picture".into());
        }
        let tb = stream.time_base;
        let tb = if tb[0] > 0 && tb[1] > 0 { tb[0] as f64 / tb[1] as f64 } else { 1e-3 };
        if stream.duration > 0 {
            shared.length.store((stream.duration as f64 * tb).to_bits(), Ordering::Relaxed);
        }
        let fr = stream.avg_frame_rate;
        let frame_len = if fr[0] > 0 && fr[1] > 0 { fr[1] as f64 / fr[0] as f64 } else { 1. / 30. };
        o.codec = (lib.avcodec_alloc_context3)(decoder);
        if o.codec.is_null() || (lib.avcodec_parameters_to_context)(o.codec, par) < 0 || (lib.avcodec_open2)(o.codec, decoder, null_mut()) < 0 {
            return Err("the decoder does not start".into());
        }
        o.packet = (lib.av_packet_alloc)();
        o.frame = (lib.av_frame_alloc)();
        if o.packet.is_null() || o.frame.is_null() {
            return Err("out of memory".into());
        }

        // where the clip's own time is on the wall's: `lap` is what the finished laps add
        let mut start = Instant::now();
        let (mut lap, mut first, mut last) = (0f64, None::<f64>, 0f64);
        let mut index = 0u64;
        // the clip's first stamp, and the place a seek is on its way to
        let (mut origin, mut wanted) = (None::<f64>, None::<f64>);
        while !shared.stop.load(Ordering::Acquire) {
            let to = shared.seek.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let (Some(to), Some(o0)) = (to, origin) {
                // back to a picture that stands on its own; the ones up to the place are only decoded
                if (lib.av_seek_frame)(o.fmt, ix, ((to + o0) / tb) as i64, AVSEEK_FLAG_BACKWARD) >= 0 {
                    (lib.avcodec_flush_buffers)(o.codec);
                    (lap, first, last, wanted) = (0., Some(o0), o0, Some(to));
                }
            }
            if shared.paused.load(Ordering::Acquire) && wanted.is_none() && shared.made.load(Ordering::Relaxed) > 0 {
                let since = Instant::now();
                std::thread::sleep(Duration::from_millis(15));
                start += since.elapsed();
                continue;
            }
            let got = (lib.av_read_frame)(o.fmt, o.packet);
            if got < 0 {
                if got != AVERROR_EOF && got != AVERROR_EAGAIN {
                    return Err("the clip stops short".into());
                }
                // the end: round again, the next lap starting where this one's last picture ends
                lap += last - first.unwrap_or(0.) + frame_len;
                (first, last, wanted) = (None, 0., None);
                if (lib.av_seek_frame)(o.fmt, ix, 0, AVSEEK_FLAG_BACKWARD) < 0 {
                    return Err("the clip cannot go round".into());
                }
                (lib.avcodec_flush_buffers)(o.codec);
                continue;
            }
            let mine = *(o.packet as *const c_int).byte_add(36) == ix; // AVPacket.stream_index, 4.4
            if mine {
                (lib.avcodec_send_packet)(o.codec, o.packet);
            }
            (lib.av_packet_unref)(o.packet);
            if !mine {
                continue;
            }
            while (lib.avcodec_receive_frame)(o.codec, o.frame) >= 0 {
                let f = &*o.frame;
                let stamp = if f.pts == AV_NOPTS_VALUE { index as f64 * frame_len } else { f.pts as f64 * tb };
                index += 1;
                let base = *first.get_or_insert(stamp);
                origin.get_or_insert(base);
                last = stamp;
                if let Some(to) = wanted {
                    if stamp - base + frame_len <= to {
                        continue;
                    }
                    // from here on the clip's time is counted from this picture
                    wanted = None;
                    let now = Instant::now();
                    start = now.checked_sub(Duration::from_secs_f64(stamp - base)).unwrap_or(now);
                }
                let due = start + Duration::from_secs_f64((lap + stamp - base).max(0.));
                let now = Instant::now();
                if now > due + Duration::from_millis(250) {
                    // far behind (the window was held, the machine slept): take the time as it is
                    start += now - due;
                } else if now + Duration::from_millis(2) < due {
                    if !wait_until(due, &shared.stop) {
                        return Ok(());
                    }
                } else if now > due + Duration::from_millis(60) {
                    continue; // a little late: skip this picture, not the next
                }
                if let Some(pic) = scale(&mut o, max_w) {
                    *shared.frame.lock().unwrap_or_else(|e| e.into_inner()) = Some(pic);
                    shared.at.store((stamp - base).to_bits(), Ordering::Relaxed);
                    shared.made.fetch_add(1, Ordering::Release);
                }
            }
        }
    }
    Ok(())
}

/// Hard cap on frames decoded while stepping from a keyframe to the target timestamp.
const MAX_GRAB_FRAMES: usize = 180;

fn grab_libav(lib: &Libav, path: &Path, at_secs: f64, max_w: u32) -> Result<Picture, String> {
    let url = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let mut o = Open { lib, fmt: null_mut(), codec: null_mut(), packet: null_mut(), frame: null_mut(), sws: null_mut(), sws_key: (0, 0, 0, 0, 0) };
    unsafe {
        if (lib.avformat_open_input)(&mut o.fmt, url.as_ptr(), std::ptr::null(), null_mut()) < 0 {
            return Err("the clip cannot be opened".into());
        }
        if (lib.avformat_find_stream_info)(o.fmt, null_mut()) < 0 {
            return Err("the clip has no streams".into());
        }
        let fmt = o.fmt;
        if fmt.is_null() || (*fmt).streams.is_null() {
            return Err("the clip has no streams".into());
        }
        let mut decoder: *const c_void = std::ptr::null();
        let ix = (lib.av_find_best_stream)(o.fmt, AVMEDIA_TYPE_VIDEO, -1, -1, &mut decoder, 0);
        if ix < 0 || decoder.is_null() || ix as u32 >= (*fmt).nb_streams {
            return Err("the clip has no picture this build can decode".into());
        }
        let stream = *(*fmt).streams.add(ix as usize);
        if stream.is_null() {
            return Err("the clip has no picture this build can decode".into());
        }
        let stream = &*stream;
        let par = stream.codecpar;
        if par.is_null() || (*par).codec_type != AVMEDIA_TYPE_VIDEO {
            return Err("the stream is not a picture".into());
        }
        let tb = stream.time_base;
        let tb = if tb[0] > 0 && tb[1] > 0 { tb[0] as f64 / tb[1] as f64 } else { 1e-3 };
        let duration = if stream.duration > 0 { stream.duration as f64 * tb } else { 0. };
        let fr = stream.avg_frame_rate;
        let frame_len = if fr[0] > 0 && fr[1] > 0 { fr[1] as f64 / fr[0] as f64 } else { 1. / 30. };
        let origin_ts = if stream.start_time != AV_NOPTS_VALUE { stream.start_time } else { 0 };
        let origin_sec = (stream.start_time != AV_NOPTS_VALUE).then_some(stream.start_time as f64 * tb);

        o.codec = (lib.avcodec_alloc_context3)(decoder);
        if o.codec.is_null() || (lib.avcodec_parameters_to_context)(o.codec, par) < 0 || (lib.avcodec_open2)(o.codec, decoder, null_mut()) < 0 {
            return Err("the decoder does not start".into());
        }
        o.packet = (lib.av_packet_alloc)();
        o.frame = (lib.av_frame_alloc)();
        if o.packet.is_null() || o.frame.is_null() {
            return Err("out of memory".into());
        }

        let target = if duration > 0. && duration <= at_secs { 0. } else { at_secs };
        let mut sought = false;
        if target > 0. {
            let seek_ts = origin_ts.saturating_add((target / tb) as i64);
            if (lib.av_seek_frame)(o.fmt, ix, seek_ts, AVSEEK_FLAG_BACKWARD) >= 0 {
                (lib.avcodec_flush_buffers)(o.codec);
                sought = true;
            }
        }
        if let Some(pic) = decode_one(&mut o, ix, tb, frame_len, target, if sought { Some(origin_sec.unwrap_or(0.)) } else { origin_sec }, max_w) {
            return Ok(pic);
        }
        if sought && (lib.av_seek_frame)(o.fmt, ix, origin_ts, AVSEEK_FLAG_BACKWARD) >= 0 {
            (lib.avcodec_flush_buffers)(o.codec);
            if let Some(pic) = decode_one(&mut o, ix, tb, frame_len, 0., origin_sec, max_w) {
                return Ok(pic);
            }
        }
        Err("the clip has no picture".into())
    }
}

/// Decodes frames until one reaches `target` seconds past `origin`, or returns the first decoded
/// frame if the clip ends sooner.
unsafe fn decode_one(o: &mut Open, ix: c_int, tb: f64, frame_len: f64, target: f64, mut origin: Option<f64>, max_w: u32) -> Option<Picture> {
    let lib = o.lib;
    let mut fallback: Option<Picture> = None;
    let mut decoded: usize = 0;
    let mut index: u64 = 0;

    let drain = |o: &mut Open, fallback: &mut Option<Picture>, decoded: &mut usize, index: &mut u64, origin: &mut Option<f64>| -> Option<Picture> {
        while unsafe { (lib.avcodec_receive_frame)(o.codec, o.frame) } >= 0 {
            let f = unsafe { &*o.frame };
            let stamp = if f.pts == AV_NOPTS_VALUE { *index as f64 * frame_len } else { f.pts as f64 * tb };
            *index += 1;
            *decoded += 1;
            let base = *origin.get_or_insert(stamp);
            if stamp - base >= target || *decoded >= MAX_GRAB_FRAMES {
                if let Some(pic) = unsafe { scale(o, max_w) } {
                    return Some(pic);
                }
            } else if fallback.is_none() {
                *fallback = unsafe { scale(o, max_w) };
            }
        }
        None
    };

    loop {
        let got = unsafe { (lib.av_read_frame)(o.fmt, o.packet) };
        if got < 0 {
            // flush buffered frames on EOF
            unsafe { (lib.avcodec_send_packet)(o.codec, std::ptr::null()) };
            if let Some(pic) = drain(o, &mut fallback, &mut decoded, &mut index, &mut origin) {
                return Some(pic);
            }
            return fallback;
        }
        let mine = unsafe { *(o.packet as *const c_int).byte_add(36) == ix }; // AVPacket.stream_index, 4.4
        if mine {
            unsafe { (lib.avcodec_send_packet)(o.codec, o.packet) };
        }
        unsafe { (lib.av_packet_unref)(o.packet) };
        if !mine {
            continue;
        }
        if let Some(pic) = drain(o, &mut fallback, &mut decoded, &mut index, &mut origin) {
            return Some(pic);
        }
    }
}

/// Bytes kept free after a picture's last row. swscale writes a row in blocks of up to 16 pixels and
/// does not stop at the row's end: a clip 300 wide shown at its own size wrote 16 bytes past the
/// picture, into whatever of the app's stood next in memory.
const ROW_ROOM: usize = 256;

/// The frame in `o.frame` as a BGRA picture at most `max_w` wide.
unsafe fn scale(o: &mut Open, max_w: u32) -> Option<Picture> {
    let lib = o.lib;
    let f = unsafe { &*o.frame };
    if f.width <= 0 || f.height <= 0 {
        return None;
    }
    let (sw, sh) = (f.width as u32, f.height as u32);
    let dw = sw.min(max_w) & !1;
    let dh = ((sh as u64 * dw as u64 / sw as u64) as u32) & !1;
    if dw < 2 || dh < 2 {
        return None;
    }
    let key = (f.width, f.height, f.format, dw as c_int, dh as c_int);
    if o.sws.is_null() || o.sws_key != key {
        unsafe {
            if !o.sws.is_null() {
                (lib.sws_free_context)(o.sws);
            }
            o.sws = (lib.sws_get_context)(key.0, key.1, key.2, key.3, key.4, AV_PIX_FMT_BGRA, SWS_BILINEAR, null_mut(), null_mut(), std::ptr::null());
        }
        o.sws_key = key;
        if o.sws.is_null() {
            return None;
        }
    }
    let len = dw as usize * dh as usize * 4;
    let mut bgra = vec![0u8; len + ROW_ROOM];
    let dst = [bgra.as_mut_ptr(), null_mut(), null_mut(), null_mut()];
    let stride = [dw as c_int * 4, 0, 0, 0];
    let src: [*const u8; 8] = f.data.map(|p| p as *const u8);
    let rows = unsafe { (lib.sws_scale)(o.sws, src.as_ptr(), f.linesize.as_ptr(), 0, f.height, dst.as_ptr(), stride.as_ptr()) };
    bgra.truncate(len);
    (rows > 0).then_some(Picture { w: dw, h: dh, bgra })
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// The numbers are the 4.4 headers', counted by hand on x86-64.
    #[test]
    fn the_structs_lie_as_ffmpeg_4_4_has_them() {
        assert_eq!(offset_of!(AvFormatContext, pb), 32);
        assert_eq!(offset_of!(AvFormatContext, nb_streams), 44);
        assert_eq!(offset_of!(AvFormatContext, streams), 48);
        assert_eq!(offset_of!(AvStream, time_base), 24);
        assert_eq!(offset_of!(AvStream, avg_frame_rate), 80);
        assert_eq!(offset_of!(AvStream, attached_pic), 88);
        assert_eq!(offset_of!(AvStream, r_frame_rate), 192);
        assert_eq!(offset_of!(AvStream, codecpar), 208);
        assert_eq!(offset_of!(AvCodecParameters, format), 28);
        assert_eq!(offset_of!(AvCodecParameters, width), 56);
        assert_eq!(offset_of!(AvCodecParameters, height), 60);
        assert_eq!(offset_of!(AvFrame, linesize), 64);
        assert_eq!(offset_of!(AvFrame, width), 104);
        assert_eq!(offset_of!(AvFrame, format), 116);
        assert_eq!(offset_of!(AvFrame, pts), 136);
        assert_eq!(size_of::<AvFrame>(), 144);
    }

    /// With MM_GPUI_LIBAV_GAME (the game's folder) and MM_GPUI_LIBAV_CLIP (a WebM or MP4) set: the
    /// real libraries open it, a picture comes, and starting and stopping it 50 times leaves nothing.
    #[test]
    fn a_real_clip_plays_and_lets_go() {
        let (Ok(game), Ok(clip)) = (std::env::var("MM_GPUI_LIBAV_GAME"), std::env::var("MM_GPUI_LIBAV_CLIP")) else { return };
        let lib = libav(Some(&game)).expect("the libraries load");
        let mut seen = 0;
        for round in 0..50 {
            let mut p = Player::start(Some(lib), Path::new(&clip), 640);
            let until = Instant::now() + Duration::from_secs(if round == 0 { 4 } else { 1 });
            let mut first = None;
            while Instant::now() < until && first.is_none() {
                first = p.take();
                assert!(p.failure().is_none(), "{:?}", p.failure());
                std::thread::sleep(Duration::from_millis(10));
            }
            let pic = first.expect("a picture comes");
            if round == 0 {
                // a second picture a second later that is not the first: the clip moves
                let until = Instant::now() + Duration::from_secs(3);
                let mut later = None;
                while Instant::now() < until && later.is_none() {
                    std::thread::sleep(Duration::from_millis(1000));
                    later = p.take();
                }
                let later = later.expect("a second picture comes");
                assert!(later.bgra != pic.bgra, "the picture does not change");
            }
            assert!(pic.w >= 2 && pic.w <= 640 && pic.bgra.len() == (pic.w * pic.h * 4) as usize);
            seen += 1;
        }
        assert_eq!(seen, 50);
    }

    /// With MM_GPUI_LIBAV_GAME and MM_GPUI_LIBAV_CLIP set: grab_frame extracts one BGRA frame.
    #[test]
    fn a_real_clip_gives_one_poster_frame() {
        let (Ok(game), Ok(clip)) = (std::env::var("MM_GPUI_LIBAV_GAME"), std::env::var("MM_GPUI_LIBAV_CLIP")) else { return };
        let lib = libav(Some(&game)).ok();
        let pic = grab_frame(lib, Path::new(&clip), 1.0, 854).expect("poster frame");
        assert!(pic.w >= 2 && pic.w <= 854 && pic.bgra.len() == (pic.w * pic.h * 4) as usize);
    }

    /// With MM_GPUI_LIBAV_GAME and MM_GPUI_LIBAV_CLIP set (a clip 300 or 350 wide shows it): what
    /// swscale writes past the last row stays in the room left for it, at every width.
    #[test]
    fn swscale_stays_in_the_room_after_the_last_row() {
        let (Ok(game), Ok(clip)) = (std::env::var("MM_GPUI_LIBAV_GAME"), std::env::var("MM_GPUI_LIBAV_CLIP")) else { return };
        let lib = libav(Some(&game)).unwrap();
        let url = CString::new(clip.as_bytes()).unwrap();
        let mut o = Open { lib, fmt: null_mut(), codec: null_mut(), packet: null_mut(), frame: null_mut(), sws: null_mut(), sws_key: (0, 0, 0, 0, 0) };
        unsafe {
            assert!((lib.avformat_open_input)(&mut o.fmt, url.as_ptr(), std::ptr::null(), null_mut()) >= 0);
            (lib.avformat_find_stream_info)(o.fmt, null_mut());
            let mut decoder: *const c_void = std::ptr::null();
            let ix = (lib.av_find_best_stream)(o.fmt, AVMEDIA_TYPE_VIDEO, -1, -1, &mut decoder, 0);
            let par = (**(*o.fmt).streams.add(ix as usize)).codecpar;
            o.codec = (lib.avcodec_alloc_context3)(decoder);
            (lib.avcodec_parameters_to_context)(o.codec, par);
            (lib.avcodec_open2)(o.codec, decoder, null_mut());
            o.packet = (lib.av_packet_alloc)();
            o.frame = (lib.av_frame_alloc)();
            loop {
                assert!((lib.av_read_frame)(o.fmt, o.packet) >= 0);
                if *(o.packet as *const c_int).byte_add(36) == ix { (lib.avcodec_send_packet)(o.codec, o.packet); }
                (lib.av_packet_unref)(o.packet);
                if (lib.avcodec_receive_frame)(o.codec, o.frame) >= 0 { break; }
            }
            let f = &*o.frame;
            for max_w in 64..=1280u32 {
                let (sw, sh) = (f.width as u32, f.height as u32);
                let dw = sw.min(max_w) & !1;
                let dh = ((sh as u64 * dw as u64 / sw as u64) as u32) & !1;
                if max_w != dw { continue; }
                let sws = (lib.sws_get_context)(f.width, f.height, f.format, dw as c_int, dh as c_int, AV_PIX_FMT_BGRA, SWS_BILINEAR, null_mut(), null_mut(), std::ptr::null());
                let len = (dw * dh * 4) as usize;
                let mut b = vec![0xA5u8; len + ROW_ROOM * 4];
                let dst = [b.as_mut_ptr(), null_mut(), null_mut(), null_mut()];
                let stride = [dw as c_int * 4, 0, 0, 0];
                let src: [*const u8; 8] = f.data.map(|p| p as *const u8);
                (lib.sws_scale)(sws, src.as_ptr(), f.linesize.as_ptr(), 0, f.height, dst.as_ptr(), stride.as_ptr());
                (lib.sws_free_context)(sws);
                let over = b[len..].iter().rposition(|&x| x != 0xA5).map_or(0, |i| i + 1);
                assert!(over <= ROW_ROOM / 2, "{dw} wide: {over} bytes");
            }
        }
    }
}
