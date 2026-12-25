//! The clip through Windows' own Media Foundation, for what the game's FFmpeg does not hand out: its
//! H.264 is built in but answers "not permitted" to anyone but the game, and most previews are H.264.
//!
//! The two libraries are looked up at run time. An N edition of Windows without the Media Feature
//! Pack has neither, and linked in the usual way they would keep the whole manager from starting.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use libloading::Library;
use windows::core::{Interface, Type, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

use super::{wait_until, Picture, Shared};

/// Media Foundation counts time in these.
const TICKS: f64 = 10_000_000.;
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

struct Mf {
    startup: unsafe extern "system" fn(u32, u32) -> HRESULT,
    shutdown: unsafe extern "system" fn() -> HRESULT,
    attributes: unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT,
    media_type: unsafe extern "system" fn(*mut *mut c_void) -> HRESULT,
    reader: unsafe extern "system" fn(PCWSTR, *mut c_void, *mut *mut c_void) -> HRESULT,
    _libs: [Library; 2],
}

fn mf() -> Result<&'static Mf, String> {
    static MF: OnceLock<Result<Mf, String>> = OnceLock::new();
    let load = || -> Result<Mf, libloading::Error> {
        unsafe {
            // by the system's own folder only: these names are not to be found beside the exe
            let open = |name: &str| libloading::os::windows::Library::load_with_flags(name, 0x800 /* LOAD_LIBRARY_SEARCH_SYSTEM32 */).map(Library::from);
            let (plat, read) = (open("mfplat.dll")?, open("mfreadwrite.dll")?);
            Ok(Mf {
                startup: *plat.get(b"MFStartup\0")?,
                shutdown: *plat.get(b"MFShutdown\0")?,
                attributes: *plat.get(b"MFCreateAttributes\0")?,
                media_type: *plat.get(b"MFCreateMediaType\0")?,
                reader: *read.get(b"MFCreateSourceReaderFromURL\0")?,
                _libs: [plat, read],
            })
        }
    };
    MF.get_or_init(|| load().map_err(|e| e.to_string())).as_ref().map_err(|e| e.clone())
}

/// COM and Media Foundation on this thread, let go of after everything made with them.
struct Started(&'static Mf);

impl Started {
    fn new() -> Result<Started, String> {
        let mf = mf()?;
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(|e| e.to_string())?;
            if let Err(e) = (mf.startup)(MF_VERSION, MFSTARTUP_LITE).ok() {
                CoUninitialize();
                return Err(e.to_string());
            }
        }
        Ok(Started(mf))
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.0.shutdown)();
            CoUninitialize();
        }
    }
}

struct Reader {
    reader: IMFSourceReader,
    w: u32,
    h: u32,
    /// bytes from one row to the next; below zero the picture stands on its head
    stride: i32,
    frame_len: f64,
    length: f64,
}

fn pair(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

unsafe fn open(mf: &Mf, path: &Path, max_w: u32) -> windows::core::Result<Reader> {
    unsafe {
        let mut raw = std::ptr::null_mut();
        let attributes: IMFAttributes = (mf.attributes)(&mut raw, 1).and_then(|| Type::from_abi(raw))?;
        // the reader turns the decoder's colours into ours and scales as well
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let mut raw = std::ptr::null_mut();
        let url = HSTRING::from(path);
        let reader: IMFSourceReader = (mf.reader)(PCWSTR(url.as_ptr()), attributes.as_raw(), &mut raw).and_then(|| Type::from_abi(raw))?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(VIDEO, true)?;
        let native = reader.GetNativeMediaType(VIDEO, 0)?;
        let (sw, sh) = pair(native.GetUINT64(&MF_MT_FRAME_SIZE)?);
        let w = sw.min(max_w) & !1;
        let h = (sh as u64 * w as u64 / sw.max(1) as u64) as u32 & !1;
        if w < 2 || h < 2 {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }
        let mut raw = std::ptr::null_mut();
        let wanted: IMFMediaType = (mf.media_type)(&mut raw).and_then(|| Type::from_abi(raw))?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        wanted.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
        reader.SetCurrentMediaType(VIDEO, None, &wanted)?;
        let got = reader.GetCurrentMediaType(VIDEO)?;
        let (w, h) = pair(got.GetUINT64(&MF_MT_FRAME_SIZE)?);
        let stride = got.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(w as i32 * 4, |s| s as i32);
        let (num, den) = native.GetUINT64(&MF_MT_FRAME_RATE).map_or((0, 0), pair);
        let length = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION);
        let length = length.ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0);
        let frame_len = if num > 0 && den > 0 { den as f64 / num as f64 } else { 1. / 30. };
        Ok(Reader { reader, w, h, stride, frame_len, length: length as f64 / TICKS })
    }
}

impl Reader {
    fn go_to(&self, seconds: f64) -> windows::core::Result<()> {
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((seconds * TICKS) as i64)) }
    }

    fn picture(&self, sample: &IMFSample) -> windows::core::Result<Option<Picture>> {
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut data, None, Some(&mut len))?;
            let bgra = rows(std::slice::from_raw_parts(data, len as usize), self.w as usize, self.h as usize, self.stride);
            buffer.Unlock()?;
            Ok(bgra.map(|bgra| Picture { w: self.w, h: self.h, bgra }))
        }
    }
}

/// Packed rows from the top down; the fourth byte of RGB32 means nothing, so it is made opaque.
fn rows(data: &[u8], w: usize, h: usize, stride: i32) -> Option<Vec<u8>> {
    let step = stride.unsigned_abs() as usize;
    if w == 0 || h == 0 || step < w * 4 || data.len() < step * (h - 1) + w * 4 {
        return None;
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let from = step * if stride < 0 { h - 1 - y } else { y };
        out.extend_from_slice(&data[from..from + w * 4]);
    }
    out.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    Some(out)
}

pub(super) fn available() -> bool {
    mf().is_ok()
}

pub(super) fn grab(path: &Path, at_secs: f64, max_w: u32) -> Result<Picture, String> {
    let started = Started::new()?;
    let r = unsafe { open(started.0, path, max_w) }.map_err(|e| e.to_string())?;
    let target = if r.length > 0. && r.length <= at_secs { 0. } else { at_secs };
    let mut sought = false;
    if target > 0. && r.go_to(target).is_ok() {
        sought = true;
    }
    let read_until = |target: f64| -> Result<Option<Picture>, String> {
        let mut fallback: Option<Picture> = None;
        let mut decoded: usize = 0;
        loop {
            let (mut flags, mut ticks, mut sample) = (0u32, 0i64, None);
            unsafe { r.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ticks), Some(&mut sample)) }.map_err(|e| e.to_string())?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(fallback);
            }
            let Some(sample) = sample else { continue };
            let stamp = ticks.max(0) as f64 / TICKS;
            decoded += 1;
            if stamp >= target || decoded >= super::MAX_GRAB_FRAMES {
                if let Some(pic) = r.picture(&sample).map_err(|e| e.to_string())? {
                    return Ok(Some(pic));
                }
                if decoded >= super::MAX_GRAB_FRAMES {
                    return Ok(fallback);
                }
            } else if fallback.is_none() {
                fallback = r.picture(&sample).map_err(|e| e.to_string())?;
            }
        }
    };
    if let Some(pic) = read_until(target)? {
        return Ok(pic);
    }
    if sought && r.go_to(0.).is_ok()
        && let Some(pic) = read_until(0.)?
    {
        return Ok(pic);
    }
    Err("the clip has no picture".into())
}

pub(super) fn run(path: &Path, max_w: u32, shared: &Shared) -> Result<(), String> {
    let started = Started::new()?;
    let r = unsafe { open(started.0, path, max_w) }.map_err(|e| e.to_string())?;
    shared.length.store(r.length.to_bits(), Ordering::Relaxed);
    // the same time keeping as the other loop's: `lap` is what the finished laps add
    let mut start = Instant::now();
    let (mut lap, mut last, mut any) = (0f64, 0f64, false);
    let mut wanted = None::<f64>;
    while !shared.stop.load(Ordering::Acquire) {
        if let Some(to) = shared.seek.lock().unwrap_or_else(|e| e.into_inner()).take()
            && r.go_to(to).is_ok()
        {
            (lap, last, wanted) = (0., 0., Some(to));
        }
        if shared.paused.load(Ordering::Acquire) && wanted.is_none() && any {
            let since = Instant::now();
            std::thread::sleep(Duration::from_millis(15));
            start += since.elapsed();
            continue;
        }
        let (mut flags, mut ticks, mut sample) = (0u32, 0i64, None);
        unsafe { r.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ticks), Some(&mut sample)) }.map_err(|e| e.to_string())?;
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            if !any {
                return Err("the clip has no picture".into());
            }
            if wanted.take().is_some() {
                start = Instant::now();
                lap = 0.;
            } else {
                lap += last + r.frame_len;
            }
            last = 0.;
            r.go_to(0.).map_err(|e| e.to_string())?;
            continue;
        }
        let Some(sample) = sample else { continue };
        let stamp = ticks.max(0) as f64 / TICKS;
        last = stamp;
        if let Some(to) = wanted {
            // the reader goes back to a picture that stands on its own: the ones up to the place are passed over
            if stamp + r.frame_len <= to {
                continue;
            }
            wanted = None;
            let now = Instant::now();
            start = now.checked_sub(Duration::from_secs_f64(stamp)).unwrap_or(now);
        }
        let due = start + Duration::from_secs_f64(lap + stamp);
        let now = Instant::now();
        if now > due + Duration::from_millis(250) {
            start += now - due;
        } else if now + Duration::from_millis(2) < due {
            if !wait_until(due, &shared.stop) {
                return Ok(());
            }
        } else if any && now > due + Duration::from_millis(60) {
            continue;
        }
        if let Some(pic) = r.picture(&sample).map_err(|e| e.to_string())? {
            any = true;
            *shared.frame.lock().unwrap_or_else(|e| e.into_inner()) = Some(pic);
            shared.at.store(stamp.to_bits(), Ordering::Relaxed);
            shared.made.fetch_add(1, Ordering::Release);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_come_from_the_top_and_opaque() {
        // two rows of one pixel, each with four bytes of padding
        let data = [1, 2, 3, 0, 9, 9, 9, 9, 4, 5, 6, 0];
        assert_eq!(rows(&data, 1, 2, 8), Some(vec![1, 2, 3, 255, 4, 5, 6, 255]));
        assert_eq!(rows(&data, 1, 2, -8), Some(vec![4, 5, 6, 255, 1, 2, 3, 255]));
        assert_eq!(rows(&data, 1, 3, 8), None);
    }

    /// With MM_GPUI_SYSTEM_CLIP (an MP4) set: it plays, seeks, and holds still when paused.
    #[test]
    fn a_real_clip_plays_seeks_and_pauses() {
        let Ok(clip) = std::env::var("MM_GPUI_SYSTEM_CLIP") else { return };
        let mut p = super::super::Player::start(None, Path::new(&clip), 640);
        let mut next = |what: &str| {
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                assert!(p.failure().is_none(), "{:?}", p.failure());
                if let Some(pic) = p.take() {
                    return (pic, p.at(), p.length());
                }
                assert!(Instant::now() < until, "{what}: no picture");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let (pic, _, length) = next("start");
        assert!(pic.w <= 640 && pic.bgra.len() == (pic.w * pic.h * 4) as usize && length > 2.);
        std::thread::sleep(Duration::from_millis(1000));
        next("playing");
        let (_, at, _) = next("playing");
        assert!((0.7..1.6).contains(&at), "a second in, it is at {at}");
        p.pause(true);
        std::thread::sleep(Duration::from_millis(200));
        p.take();
        p.seek(length / 2.);
        std::thread::sleep(Duration::from_millis(1500));
        assert!(p.take().is_some() && (p.at() - length / 2.).abs() < 0.2, "paused, it shows the place: {}", p.at());
        std::thread::sleep(Duration::from_millis(300));
        assert!(p.take().is_none(), "and stays there");
    }
}
