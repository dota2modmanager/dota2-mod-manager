//! WASAPI loopback recorder on a background thread, writing a 16-bit mono PCM WAV at the output
//! device's sample rate (the same format `record.ps1` wrote and `hear.rs` reads).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// Handle to a running background loopback recording thread.
pub struct Recorder {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<Result<String, String>>>,
}

impl Recorder {
    #[cfg(any(windows, test))]
    pub(crate) fn new(stop: Arc<AtomicBool>, join: JoinHandle<Result<String, String>>) -> Self {
        Self {
            stop,
            join: Some(join),
        }
    }

    /// Ask the recorder thread to stop, wait for it to flush the WAV, and return its result.
    pub fn stop_and_join(mut self) -> Result<String, String> {
        self.stop.store(true, Ordering::SeqCst);
        match self.join.take() {
            Some(handle) => handle
                .join()
                .map_err(|_| "bench: recorder thread panicked".to_string())?,
            None => Ok(String::new()),
        }
    }

    /// Signal the recorder thread to stop without blocking (used in emergency console-close cleanup).
    pub fn detach_after_stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.join = None;
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

/// Mix a captured WASAPI packet into 16-bit mono samples, matching `record.ps1`'s channel average,
/// silence handling and scaling (`(short)(v * 32767)`).
pub fn mix_packet_to_mono_i16(
    bytes: &[u8],
    frames: usize,
    channels: usize,
    block: usize,
    bits: u16,
    silent: bool,
    out: &mut Vec<i16>,
) {
    if silent || channels == 0 || block == 0 {
        out.resize(out.len() + frames, 0);
        return;
    }
    let sample_bytes = usize::from(bits / 8);
    out.reserve(frames);
    for f in 0..frames {
        let mut sum = 0.0_f64;
        for c in 0..channels {
            let at = f * block + c * sample_bytes;
            let sample = if bits == 32 {
                bytes
                    .get(at..at + 4)
                    .and_then(|s| s.try_into().ok())
                    .map_or(0.0, |b| f64::from(f32::from_le_bytes(b)))
            } else {
                bytes
                    .get(at..at + 2)
                    .and_then(|s| s.try_into().ok())
                    .map_or(0.0, |b| f64::from(i16::from_le_bytes(b)) / 32768.0)
            };
            sum += sample;
        }
        let v = (sum / channels as f64).clamp(-1.0, 1.0);
        out.push((v * 32767.0) as i16);
    }
}

/// Encode 16-bit mono PCM samples into a RIFF/WAVE byte buffer at `rate` Hz.
pub fn encode_wav_mono_16(rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate.saturating_mul(2)).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    use super::{encode_wav_mono_16, mix_packet_to_mono_i16, Recorder};

    struct ComGuard(bool);

    impl ComGuard {
        fn init() -> Result<Self, String> {
            // SAFETY: initializes COM on this dedicated worker thread; paired with CoUninitialize on drop.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.is_ok() {
                Ok(Self(true))
            } else {
                Err(format!(
                    "bench: CoInitializeEx failed: 0x{:08x}",
                    hr.0 as u32
                ))
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: balances the successful CoInitializeEx on this thread.
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct CoTaskMemGuard(*mut WAVEFORMATEX);

    impl Drop for CoTaskMemGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` was allocated by `IAudioClient::GetMixFormat` via COM task memory.
            unsafe {
                CoTaskMemFree(Some(self.0 as *const c_void));
            }
        }
    }

    struct AudioStartGuard<'a>(&'a IAudioClient);

    impl Drop for AudioStartGuard<'_> {
        fn drop(&mut self) {
            // SAFETY: stops the started IAudioClient on every exit path.
            let _ = unsafe { self.0.Stop() };
        }
    }

    struct CaptureBufferGuard<'a> {
        cap: &'a IAudioCaptureClient,
        frames: u32,
    }

    impl Drop for CaptureBufferGuard<'_> {
        fn drop(&mut self) {
            // SAFETY: releases the packet previously acquired from `GetBuffer`.
            let _ = unsafe { self.cap.ReleaseBuffer(self.frames) };
        }
    }

    fn record_loopback(
        out_path: &Path,
        max_seconds: f64,
        stop: &AtomicBool,
    ) -> Result<String, String> {
        let _com = ComGuard::init()?;

        // SAFETY: COM is initialized on this thread; returns a ref-counted IMMDeviceEnumerator.
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|e| format!("bench: MMDeviceEnumerator failed: {e}"))?;

        // SAFETY: enumerator is a valid COM interface.
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
            .map_err(|e| format!("bench: no output device: {e}"))?;

        // SAFETY: activates IAudioClient on the default render endpoint.
        let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }
            .map_err(|e| format!("bench: Activate failed: {e}"))?;

        // SAFETY: returns a COM-allocated WAVEFORMATEX; wrapped immediately in CoTaskMemGuard.
        let fmt_ptr = unsafe { client.GetMixFormat() }
            .map_err(|e| format!("bench: GetMixFormat failed: {e}"))?;
        let _fmt_guard = CoTaskMemGuard(fmt_ptr);

        // SAFETY: `fmt_ptr` is non-null and points to a valid WAVEFORMATEX returned by GetMixFormat.
        let (channels, rate, block, bits) = unsafe {
            let fmt = &*fmt_ptr;
            (
                usize::from(fmt.nChannels),
                fmt.nSamplesPerSec,
                usize::from(fmt.nBlockAlign),
                fmt.wBitsPerSample,
            )
        };
        if channels == 0 || rate == 0 || block == 0 || (bits != 16 && bits != 32) {
            return Err(format!(
                "bench: unsupported WASAPI mix format ({channels} ch, {rate} Hz, {bits} bits)"
            ));
        }

        // Loopback, shared mode, one second of buffer (10,000,000 * 100 ns).
        // SAFETY: `fmt_ptr` is the device's own mix format.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                10_000_000,
                0,
                fmt_ptr,
                None,
            )
        }
        .map_err(|e| format!("bench: IAudioClient::Initialize failed: {e}"))?;

        // SAFETY: `client` was initialized above.
        let cap: IAudioCaptureClient = unsafe { client.GetService() }
            .map_err(|e| format!("bench: IAudioClient::GetService failed: {e}"))?;

        let mut samples: Vec<i16> = Vec::new();
        let mut written: i64 = 0;
        let mut first: Option<i64> = None;

        // SAFETY: starts the initialized client; stopped by AudioStartGuard on drop.
        unsafe { client.Start() }.map_err(|e| format!("bench: IAudioClient::Start failed: {e}"))?;
        let start_guard = AudioStartGuard(&client);

        let start = Instant::now();
        let limit = Duration::from_secs_f64(max_seconds.max(0.0));
        while start.elapsed() < limit && !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
            // SAFETY: capture client belongs to the started audio client.
            let mut size = unsafe { cap.GetNextPacketSize() }
                .map_err(|e| format!("bench: GetNextPacketSize failed: {e}"))?;
            while size > 0 {
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                let mut pos = 0u64;
                let mut qpc = 0u64;
                // SAFETY: all out pointers are valid stack locals; ReleaseBuffer is guaranteed by guard.
                unsafe {
                    cap.GetBuffer(
                        &mut data,
                        &mut frames,
                        &mut flags,
                        Some(&mut pos),
                        Some(&mut qpc),
                    )
                }
                .map_err(|e| format!("bench: GetBuffer failed: {e}"))?;
                let _buf_guard = CaptureBufferGuard { cap: &cap, frames };

                // The device's position says where the packet belongs: while nothing plays it hands
                // no packets at all, so silence is written in to keep the recording in time.
                let first_pos = *first.get_or_insert_with(|| {
                    pos as i64 - (start.elapsed().as_secs_f64() * f64::from(rate)) as i64
                });
                let want = pos as i64 - first_pos;
                if want > written {
                    let pad = (want - written) as usize;
                    samples.resize(samples.len() + pad, 0);
                    written = want;
                }

                let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null();
                let frames_usize = frames as usize;
                let bytes = if silent {
                    &[][..]
                } else {
                    // SAFETY: WASAPI guarantees `data` points to `frames * block` readable bytes until ReleaseBuffer.
                    unsafe { std::slice::from_raw_parts(data, frames_usize * block) }
                };
                mix_packet_to_mono_i16(
                    bytes,
                    frames_usize,
                    channels,
                    block,
                    bits,
                    silent,
                    &mut samples,
                );
                written += frames_usize as i64;

                drop(_buf_guard);
                // SAFETY: querying next queued packet after releasing the previous buffer.
                size = unsafe { cap.GetNextPacketSize() }
                    .map_err(|e| format!("bench: GetNextPacketSize failed: {e}"))?;
            }
        }

        drop(start_guard);
        let wav = encode_wav_mono_16(rate, &samples);
        std::fs::write(out_path, &wav).map_err(|e| format!("{}: {e}", out_path.display()))?;
        Ok(format!(
            "{rate} Hz, {:.1} s",
            samples.len() as f64 / f64::from(rate)
        ))
    }

    pub fn start_recording(out_path: PathBuf, max_seconds: f64) -> Result<Recorder, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let join = thread::Builder::new()
            .name("dota-bench-record".into())
            .spawn(move || record_loopback(&out_path, max_seconds, &stop_flag))
            .map_err(|e| format!("bench: recorder thread failed to start: {e}"))?;
        Ok(Recorder::new(stop, join))
    }
}

#[cfg(windows)]
pub use os::start_recording;
