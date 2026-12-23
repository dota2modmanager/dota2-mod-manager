//! ffmpeg, run as a program of its own for what the window used to do with the browser's codecs:
//! the main menu background (renderer/catalog/background/encode.ts) and a song in any format
//! (renderer/catalog/music/song.ts). No library, no shell: the arguments are an array, the input
//! format is named from a list of extensions, and only `file` and `pipe` may be opened, so a file
//! from the user cannot make it read a playlist, another file or the network. Input and output
//! live in a folder of their own that is removed however the run ends.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::i18n::t;

/// encode.ts MAX_SECONDS and MAX_BYTES: the longest clip, and what the menu plays at most.
pub const MAX_SECONDS: f64 = 30.0;
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// encode.ts AIM_BYTES: what the bitrate aims at, under MAX_BYTES.
const AIM_BYTES: f64 = 15.0 * 1024.0 * 1024.0;
/// encode.ts STILL_SECONDS.
const STILL_SECONDS: f64 = 2.0;
/// song.ts MAX_SECONDS and RATE.
pub const MAX_SONG_SECONDS: f64 = 600.0;
const RATE: u32 = 44100;
/// Time limits of a run: a 30 s VP9 clip on a slow processor, and ten minutes of audio.
const BACKGROUND_MS: u64 = 15 * 60_000;
const SONG_MS: u64 = 5 * 60_000;
const PROBE_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Still,
    Animation,
    Video,
}

/// A picture or video extension to what it is and the demuxer ffmpeg is told to use for it.
pub fn video_format(ext: &str) -> Option<(Kind, &'static str)> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "png" => (Kind::Still, "png_pipe"),
        "jpg" | "jpeg" => (Kind::Still, "jpeg_pipe"),
        "bmp" => (Kind::Still, "bmp_pipe"),
        "webp" => (Kind::Still, "webp_pipe"),
        "avif" => (Kind::Still, "mov"),
        "gif" => (Kind::Animation, "gif"),
        "mp4" | "m4v" | "mov" => (Kind::Video, "mov"),
        "webm" | "mkv" => (Kind::Video, "matroska"),
        "avi" => (Kind::Video, "avi"),
        "wmv" => (Kind::Video, "asf"),
        "flv" => (Kind::Video, "flv"),
        "mpg" | "mpeg" => (Kind::Video, "mpeg"),
        "ogv" => (Kind::Video, "ogg"),
        _ => return None,
    })
}

/// A song's extension to the demuxer ffmpeg is told to use for it.
pub fn audio_format(ext: &str) -> Option<&'static str> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "mp3" => "mp3",
        "wav" => "wav",
        "flac" => "flac",
        "ogg" | "oga" | "opus" => "ogg",
        "m4a" | "mp4" => "mov",
        "aac" => "aac",
        "wma" => "asf",
        "aif" | "aiff" => "aiff",
        _ => return None,
    })
}

/// encode.ts fitSize: the source fitted into 1920x1080 without growing, each side even.
pub fn fit_size(w: u32, h: u32) -> (u32, u32) {
    let scale = (1920.0 / w.max(1) as f64).min(1080.0 / h.max(1) as f64).min(1.0);
    let even = |n: u32| (((n as f64 * scale) / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

/// encode.ts bitrateFor (no cover): sharp enough for its size, small enough for the menu to play.
pub fn bitrate_for(width: u32, height: u32, motion: bool, seconds: f64) -> u64 {
    if !motion {
        return 2_000_000;
    }
    let by_size = (width as f64 * height as f64 * 2.4).round();
    let by_length = (AIM_BYTES * 8.0 / seconds.max(1.0)).floor();
    8_000_000f64.min(by_size).min(by_length) as u64
}

/// What `ffmpeg -i file` says of a file: the picture's size and how long it plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub width: u32,
    pub height: u32,
    pub seconds: Option<f64>,
}

/// The size and length out of ffmpeg's description of an input (stderr of a run with no output).
pub fn parse_probe(text: &str) -> Option<Probe> {
    let seconds = text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("Duration:")?;
        let clock = rest.trim().split(',').next()?;
        let mut p = clock.split(':');
        let (h, m, s) = (p.next()?.parse::<f64>().ok()?, p.next()?.parse::<f64>().ok()?, p.next()?.parse::<f64>().ok()?);
        Some(h * 3600.0 + m * 60.0 + s)
    });
    let line = text.lines().find(|l| l.contains("Video:"))?;
    let after = &line[line.find("Video:")? + 6..];
    let (mut width, mut height) = after.split(|c: char| c == ',' || c.is_whitespace()).find_map(|tok| {
        let tok = tok.trim_matches(|c| c == ')' || c == '(' || c == '[' || c == ']');
        let (a, b) = tok.split_once('x')?;
        let (w, h) = (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?);
        (w >= 2 && h >= 2).then_some((w, h))
    })?;
    // a phone's video is stored sideways and ffmpeg turns it upright
    let turned = text.lines().any(|l| {
        l.split("rotation of ").nth(1).and_then(|r| r.split_whitespace().next()?.parse::<f64>().ok()).is_some_and(|d| {
            let d = d.abs() % 180.0;
            (d - 90.0).abs() < 1.0
        })
    });
    if turned {
        std::mem::swap(&mut width, &mut height);
    }
    Some(Probe { width, height, seconds })
}

/// One line of `-progress pipe:1`: the time encoded so far, in seconds.
pub fn parse_progress(line: &str) -> Option<f64> {
    let us = line.trim().strip_prefix("out_time_us=")?.parse::<f64>().ok()?;
    (us >= 0.0).then_some(us / 1_000_000.0)
}

/// The last line ffmpeg said on stderr: what went wrong.
pub fn last_line(stderr: &str) -> String {
    stderr.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("").to_string()
}

/// The video filter: fitted into 1920x1080 at the size encode.ts would give it, even sides.
pub fn scale_filter(width: u32, height: u32) -> String {
    format!("scale={width}:{height}:flags=lanczos,setsar=1")
}

/// The arguments every run starts with.
fn base_args(format: &str, input: &str) -> Vec<String> {
    ["-nostdin", "-hide_banner", "-v", "error", "-protocol_whitelist", "file,pipe", "-y", "-f"]
        .iter()
        .map(|s| s.to_string())
        .chain([format.to_string(), "-i".to_string(), input.to_string()])
        .collect()
}

/// The arguments of the background's run, the input and output named by file name in the cwd.
pub fn background_args(kind: Kind, format: &str, input: &str, probe: &Probe, output: &str) -> Vec<String> {
    let motion = kind != Kind::Still;
    let seconds = probe.seconds.unwrap_or(MAX_SECONDS).min(MAX_SECONDS);
    let (w, h) = fit_size(probe.width, probe.height);
    let mut a: Vec<String> = Vec::new();
    if kind == Kind::Still {
        // a one-frame picture read at 1 fps: the loop below makes two frames a second apart
        a.extend(["-nostdin", "-hide_banner", "-v", "error", "-protocol_whitelist", "file,pipe", "-y"].map(String::from));
        // only the picture demuxers know -framerate: an AVIF comes through mov, which refuses it
        if format.ends_with("_pipe") {
            a.extend(["-framerate", "1"].map(String::from));
        }
        a.extend(["-f", format, "-i", input].map(String::from));
    } else {
        a.extend(base_args(format, input));
    }
    let filter = if motion { scale_filter(w, h) } else { format!("{},loop=loop=1:size=1:start=0", scale_filter(w, h)) };
    let length = if motion { MAX_SECONDS } else { STILL_SECONDS };
    let (filter, length) = (filter.as_str(), length.to_string());
    a.extend(["-an", "-sn", "-dn", "-map", "0:v:0", "-vf", filter, "-t", length.as_str()].map(String::from));
    a.extend(["-c:v", "libvpx-vp9", "-pix_fmt", "yuv420p", "-deadline", "good", "-cpu-used", "4", "-row-mt", "1"].map(String::from));
    let rate = bitrate_for(w, h, motion, seconds).to_string();
    a.extend(["-b:v", rate.as_str()].map(String::from));
    a.extend(["-force_key_frames", "expr:gte(t,n_forced*2)"].map(String::from));
    if motion {
        a.extend(["-fpsmax", "30"].map(String::from));
    } else {
        a.extend(["-r", "1"].map(String::from));
    }
    a.extend(["-progress", "pipe:1", "-nostats", "-f", "webm", output].map(String::from));
    a
}

/// The hero picker's movies are 256x256 VP8; the user's is cut to that from the middle, and kept
/// short like theirs (5.x's cut.ts).
pub const PORTRAIT_SIDE: u32 = 256;
pub const PORTRAIT_SECONDS: f64 = 12.0;

/// The arguments of the portrait movie's run.
pub fn portrait_args(format: &str, input: &str, output: &str) -> Vec<String> {
    let mut a = base_args(format, input);
    let side = PORTRAIT_SIDE;
    let filter = format!("scale={side}:{side}:force_original_aspect_ratio=increase:flags=lanczos,crop={side}:{side},setsar=1");
    let long = PORTRAIT_SECONDS.to_string();
    a.extend(["-an", "-sn", "-dn", "-map", "0:v:0", "-vf", filter.as_str(), "-t", long.as_str()].map(String::from));
    a.extend(["-c:v", "libvpx", "-pix_fmt", "yuv420p", "-deadline", "good", "-cpu-used", "2", "-b:v", "1500k"].map(String::from));
    a.extend(["-force_key_frames", "expr:gte(t,n_forced*2)", "-fpsmax", "30"].map(String::from));
    a.extend(["-progress", "pipe:1", "-nostats", "-f", "webm", output].map(String::from));
    a
}

/// The arguments of a song's run: 16-bit stereo 44.1 kHz WAV, ten minutes at most.
pub fn song_args(format: &str, input: &str, output: &str) -> Vec<String> {
    let mut a = base_args(format, input);
    let (long, rate) = (MAX_SONG_SECONDS.to_string(), RATE.to_string());
    a.extend(["-vn", "-sn", "-dn", "-map", "0:a:0", "-t", long.as_str()].map(String::from));
    a.extend(["-ac", "2", "-ar", rate.as_str(), "-c:a", "pcm_s16le"].map(String::from));
    a.extend(["-progress", "pipe:1", "-nostats", "-f", "wav", output].map(String::from));
    a
}

/// song.ts duration for a WAV: the data's bytes over the byte rate.
pub fn wav_seconds(b: &[u8]) -> f64 {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return 0.0;
    }
    let (mut rate, mut at) = (0u32, 12usize);
    while at + 8 <= b.len() {
        let size = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        match &b[at..at + 4] {
            b"fmt " if at + 20 <= b.len() => rate = u32::from_le_bytes([b[at + 16], b[at + 17], b[at + 18], b[at + 19]]),
            b"data" => {
                // the header of a file ffmpeg wrote to a pipe says 0xFFFFFFFF; a file says the truth
                let n = if size == 0xFFFF_FFFF || at + 8 + size > b.len() { b.len() - at - 8 } else { size };
                return if rate > 0 { n as f64 / rate as f64 } else { 0.0 };
            }
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    0.0
}

/// Where ffmpeg is: the tool downloaded into userData, and off Windows the one on PATH.
pub fn exe_path(user_data: &Path) -> Option<PathBuf> {
    if let Some(p) = crate::toolchain::Toolchain::new(user_data, None).path_of("ffmpeg") {
        return Some(p);
    }
    if cfg!(unix) {
        let path = std::env::var_os("PATH")?;
        return std::env::split_paths(&path).map(|d| d.join("ffmpeg")).find(|p| p.is_file());
    }
    None
}

/// A folder of the run's own, removed when it is dropped.
struct Work(PathBuf);

impl Work {
    fn new(root: &Path) -> Result<Work, String> {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = root.join(format!("run-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Work(dir))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The user's file in the run's folder under a name of ours: a link where the disk allows, else a copy.
fn bring_in(src: &Path, to: &Path) -> Result<(), String> {
    std::fs::hard_link(src, to).or_else(|_| std::fs::copy(src, to).map(|_| ())).map_err(|e| e.to_string())
}

/// ffmpeg run to its end in `cwd`: (exit code, stderr). Each line of its stdout goes to `on_line`.
/// Killed at the time limit.
fn run(exe: &Path, args: &[String], cwd: &Path, timeout_ms: u64, on_line: &mut dyn FnMut(&str)) -> Result<(i32, String), String> {
    let mut cmd = Command::new(exe);
    cmd.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::host_env::apply(&mut cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    let mut child = cmd.spawn().map_err(|e| format!("ffmpeg: {e}"))?;
    let (tx, rx) = mpsc::channel::<String>();
    let out = child.stdout.take();
    let a = std::thread::spawn(move || {
        if let Some(out) = out {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        }
    });
    let err = Arc::new(Mutex::new(Vec::<u8>::new()));
    let errs = child.stderr.take();
    let sink = err.clone();
    let b = std::thread::spawn(move || {
        let Some(mut src) = errs else { return };
        let mut buf = [0u8; 4096];
        while let Ok(n) = src.read(&mut buf) {
            if n == 0 {
                break;
            }
            let mut v = sink.lock().unwrap_or_else(|e| e.into_inner());
            v.extend_from_slice(&buf[..n]);
            // only the end of it is read, and a chatty run must not grow without bound
            if v.len() > 64 * 1024 {
                let cut = v.len() - 32 * 1024;
                v.drain(..cut);
            }
        }
    });
    let start = Instant::now();
    let status = loop {
        while let Ok(l) = rx.try_recv() {
            on_line(&l);
        }
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if timeout_ms > 0 && start.elapsed() > Duration::from_millis(timeout_ms) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = (a.join(), b.join());
            return Err(format!("ffmpeg: timed out after {} s", timeout_ms / 1000));
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    let _ = (a.join(), b.join());
    while let Ok(l) = rx.try_recv() {
        on_line(&l);
    }
    let text = String::from_utf8_lossy(&err.lock().unwrap_or_else(|e| e.into_inner())).into_owned();
    Ok((status.code().unwrap_or(-1), text))
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// A finished background: the WebM, its size and how long it plays.
#[derive(Debug)]
pub struct Clip {
    pub webm: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
}

/// encode.ts encodeBackground: the picture, GIF or video as the menu's VP9 WebM. `progress` hears
/// a part from 0 to 1 while a clip is encoded.
pub fn background(exe: &Path, work_root: &Path, src: &Path, progress: &mut dyn FnMut(f64)) -> Result<Clip, String> {
    let Some((kind, format)) = video_format(&ext_of(src)) else { return Err(t("Нужна картинка, GIF или видео", &[])) };
    let longest = if kind == Kind::Still { None } else { Some(MAX_SECONDS) };
    let args = |input: &str, probe: &Probe, output: &str| background_args(kind, format, input, probe, output);
    encode(exe, work_root, src, format, longest, &args, &|p| fit_size(p.width, p.height), progress)
}

/// A GIF or video as the movie the hero picker plays for a hero.
pub fn portrait(exe: &Path, work_root: &Path, src: &Path, progress: &mut dyn FnMut(f64)) -> Result<Clip, String> {
    let format = match video_format(&ext_of(src)) {
        Some((Kind::Animation | Kind::Video, format)) => format,
        _ => return Err(t("Нужно видео или GIF", &[])),
    };
    let args = |input: &str, _: &Probe, output: &str| portrait_args(format, input, output);
    encode(exe, work_root, src, format, Some(PORTRAIT_SECONDS), &args, &|_| (PORTRAIT_SIDE, PORTRAIT_SIDE), progress)
}

/// `src` made into a WebM: `args` names the run's arguments (input, what the input is, output),
/// `longest` is how much of it is taken, None for a still picture.
#[allow(clippy::too_many_arguments)]
fn encode(
    exe: &Path,
    work_root: &Path,
    src: &Path,
    format: &str,
    longest: Option<f64>,
    args: &dyn Fn(&str, &Probe, &str) -> Vec<String>,
    sides: &dyn Fn(&Probe) -> (u32, u32),
    progress: &mut dyn FnMut(f64),
) -> Result<Clip, String> {
    let ext = ext_of(src);
    let work = Work::new(work_root)?;
    let (input, output) = (format!("in.{ext}"), "out.webm");
    bring_in(src, &work.0.join(&input))?;
    // a run with no output prints what the input is and then fails: that is the probe
    let mut probe_args = base_args(format, &input);
    probe_args[3] = "info".into();
    let (_, said) = run(exe, &probe_args, &work.0, PROBE_MS, &mut |_| {})?;
    let Some(probe) = parse_probe(&said) else {
        return Err(t("Этот файл окно прочитать не смогло: {0}", &[json!(file_name(src))]));
    };
    let total = longest.map_or(STILL_SECONDS, |most| probe.seconds.unwrap_or(most).min(most));
    let args = args(&input, &probe, output);
    let mut hear = |l: &str| {
        if let Some(s) = parse_progress(l) {
            progress((s / total.max(0.1)).clamp(0.0, 1.0));
        }
    };
    let (code, said) = run(exe, &args, &work.0, BACKGROUND_MS, &mut hear)?;
    if code != 0 {
        return Err(failure(&said, src));
    }
    let size = std::fs::metadata(work.0.join(output)).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(t("Получилось больше 20 МБ: возьми ролик короче", &[]));
    }
    let webm = std::fs::read(work.0.join(output)).map_err(|e| e.to_string())?;
    let (width, height) = sides(&probe);
    progress(1.0);
    Ok(Clip { webm, width, height, seconds: total })
}

/// song.ts songBytes: a song as 16-bit stereo 44.1 kHz WAV, and how long it plays.
pub fn song(exe: &Path, work_root: &Path, src: &Path, progress: &mut dyn FnMut(f64)) -> Result<(Vec<u8>, f64), String> {
    let ext = ext_of(src);
    let Some(format) = audio_format(&ext) else {
        return Err(t("Этот файл окно прочитать не смогло: {0}", &[json!(file_name(src))]));
    };
    let work = Work::new(work_root)?;
    let (input, output) = (format!("in.{ext}"), "out.wav");
    bring_in(src, &work.0.join(&input))?;
    let mut probe_args = base_args(format, &input);
    probe_args[3] = "info".into();
    let (_, said) = run(exe, &probe_args, &work.0, PROBE_MS, &mut |_| {})?;
    let total = said
        .lines()
        .find_map(|l| {
            let clock = l.trim().strip_prefix("Duration:")?.trim().split(',').next()?.to_string();
            let mut p = clock.split(':');
            Some(p.next()?.parse::<f64>().ok()? * 3600.0 + p.next()?.parse::<f64>().ok()? * 60.0 + p.next()?.parse::<f64>().ok()?)
        })
        .unwrap_or(0.0)
        .min(MAX_SONG_SECONDS);
    let mut hear = |l: &str| {
        if let (Some(s), true) = (parse_progress(l), total > 0.0) {
            progress((s / total).clamp(0.0, 1.0));
        }
    };
    let (code, said) = run(exe, &song_args(format, &input, output), &work.0, SONG_MS, &mut hear)?;
    if code != 0 {
        return Err(failure(&said, src));
    }
    let wav = std::fs::read(work.0.join(output)).map_err(|e| e.to_string())?;
    let seconds = wav_seconds(&wav);
    Ok((wav, seconds))
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A failed run's message: ffmpeg's own last line, or the file's name when it said nothing.
fn failure(stderr: &str, src: &Path) -> String {
    let line = last_line(stderr);
    if line.is_empty() {
        t("Этот файл окно прочитать не смогло: {0}", &[json!(file_name(src))])
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_fitted_and_even() {
        assert_eq!(fit_size(3840, 2160), (1920, 1080));
        assert_eq!(fit_size(1000, 501), (1000, 502));
        assert_eq!(fit_size(4000, 3000), (1440, 1080));
        assert_eq!(fit_size(640, 360), (640, 360));
        assert_eq!(fit_size(1, 1), (2, 2));
    }

    #[test]
    fn bitrate_follows_encode_ts() {
        assert_eq!(bitrate_for(1920, 1080, false, 2.0), 2_000_000);
        assert_eq!(bitrate_for(1920, 1080, true, 30.0), 4_194_304);
        assert_eq!(bitrate_for(640, 360, true, 10.0), 552_960);
        assert_eq!(bitrate_for(1920, 1080, true, 0.5), 4_976_640);
        assert_eq!(bitrate_for(7680, 4320, true, 1.0), 8_000_000);
    }

    #[test]
    fn progress_and_last_line() {
        assert_eq!(parse_progress("out_time_us=1500000"), Some(1.5));
        assert_eq!(parse_progress("out_time_us=N/A"), None);
        assert_eq!(parse_progress("frame=12"), None);
        assert_eq!(last_line("first\nsecond error\n\n"), "second error");
        assert_eq!(last_line(""), "");
    }

    #[test]
    fn probe_reads_size_length_and_turn() {
        let said = "Input #0, mov,mp4, from 'in.mp4':\n  Duration: 00:01:05.50, start: 0.0, bitrate: 1234 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1280x720 [SAR 1:1 DAR 16:9], 30 fps";
        assert_eq!(parse_probe(said), Some(Probe { width: 1280, height: 720, seconds: Some(65.5) }));
        let turned = format!("{said}\n    Side data:\n      displaymatrix: rotation of -90.00 degrees");
        assert_eq!(parse_probe(&turned).map(|p| (p.width, p.height)), Some((720, 1280)));
        assert_eq!(parse_probe("Duration: N/A\nStream #0:0: Video: gif, bgra, 480x270, 10 fps").map(|p| (p.width, p.seconds)), Some((480, None)));
        assert_eq!(parse_probe("nothing here"), None);
    }

    #[test]
    fn formats_come_from_the_list() {
        assert_eq!(video_format("GIF"), Some((Kind::Animation, "gif")));
        assert_eq!(video_format("mp4"), Some((Kind::Video, "mov")));
        assert_eq!(video_format("m3u8"), None);
        assert_eq!(audio_format("FLAC"), Some("flac"));
        assert_eq!(audio_format("m3u"), None);
    }

    #[test]
    fn arguments_never_leave_whitelisted_protocols() {
        let probe = Probe { width: 3840, height: 2160, seconds: Some(12.0) };
        let a = background_args(Kind::Video, "mov", "in.mp4", &probe, "out.webm");
        let at = |k: &str| a.iter().position(|x| x == k).unwrap();
        assert_eq!(a[at("-protocol_whitelist") + 1], "file,pipe");
        assert_eq!(a[at("-f") + 1], "mov");
        assert_eq!(a[at("-i") + 1], "in.mp4");
        assert!(a.contains(&"-an".to_string()) && a.contains(&"libvpx-vp9".to_string()));
        assert!(a.contains(&"scale=1920:1080:flags=lanczos,setsar=1".to_string()));
        assert_eq!(a[at("-b:v") + 1], "4976640");
        assert_eq!(a.last().unwrap(), "out.webm");
        let still = background_args(Kind::Still, "png_pipe", "in.png", &probe, "out.webm");
        assert!(still.iter().any(|x| x.contains("loop=loop=1")));
        assert_eq!(still[still.iter().position(|x| x == "-t").unwrap() + 1], "2");
        let s = song_args("flac", "in.flac", "out.wav");
        assert!(s.windows(2).any(|w| w == ["-ar", "44100"]) && s.windows(2).any(|w| w == ["-c:a", "pcm_s16le"]));
    }

    #[test]
    fn a_portrait_movie_is_cut_to_the_games_size_and_length() {
        let a = portrait_args("gif", "in.gif", "out.webm");
        let after = |k: &str| a[a.iter().position(|x| x == k).unwrap() + 1].as_str();
        assert_eq!((after("-c:v"), after("-t"), after("-protocol_whitelist")), ("libvpx", "12", "file,pipe"));
        assert!(after("-vf").ends_with("crop=256:256,setsar=1"));
        let refused = portrait(Path::new("ffmpeg"), Path::new("."), Path::new("a.png"), &mut |_| {});
        assert!(refused.is_err(), "a picture that does not move is not a movie");
    }

    /// With MM_TEST_FFMPEG: a wide GIF through the real encoder, read back as what the game plays.
    #[test]
    #[ignore = "needs ffmpeg"]
    fn a_gif_becomes_a_movie_the_picker_plays() {
        let Some(exe) = std::env::var_os("MM_TEST_FFMPEG").map(PathBuf::from) else { return };
        let dir = std::env::temp_dir().join(format!("mm-portrait-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let args: Vec<String> = ["-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=10:duration=3", "in.gif"].map(String::from).into();
        assert_eq!(run(&exe, &args, &dir, PROBE_MS, &mut |_| {}).unwrap().0, 0);
        let mut last = 0.0;
        let clip = portrait(&exe, &dir, &dir.join("in.gif"), &mut |p| last = p).unwrap();
        assert_eq!((clip.width, clip.height, last), (256, 256, 1.0));
        assert_eq!(crate::menu_background::webm_problem(&clip.webm, crate::hero_portrait_service::MAX_MOVIE), None);
        std::fs::write(dir.join("back.webm"), &clip.webm).unwrap();
        let (_, said) = run(&exe, &["-hide_banner", "-i", "back.webm"].map(String::from), &dir, PROBE_MS, &mut |_| {}).unwrap();
        assert!(said.contains("vp8"), "{said}");
        assert_eq!(parse_probe(&said).map(|p| (p.width, p.height)), Some((256, 256)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wav_length_is_data_over_byte_rate() {
        let mut w = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        w.extend([16, 0, 0, 0, 1, 0, 2, 0]);
        w.extend(44100u32.to_le_bytes());
        w.extend((44100u32 * 4).to_le_bytes());
        w.extend([4, 0, 16, 0]);
        w.extend(b"data");
        w.extend((44100u32 * 4 * 3).to_le_bytes());
        w.extend(vec![0u8; 44100 * 4 * 3]);
        assert!((wav_seconds(&w) - 3.0).abs() < 1e-9);
        assert_eq!(wav_seconds(b"nope"), 0.0);
    }
}
