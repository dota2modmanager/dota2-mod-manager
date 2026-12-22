//! A sound heard from the window (catalog/modal/SoundList.tsx plays an Audio element there). One
//! sound at a time. Windows plays through winmm's MCI, which reads wav and mp3; Linux and macOS
//! hand a temporary file to the system's own player (pw-play, paplay, aplay, afplay). Where there
//! is none, `available` is false and the window shows no play button.

use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Mutex;

/// What is playing now: the file it reads (deleted when the next sound starts) and, off Windows,
/// the player's process.
struct Now {
    tag: String,
    file: PathBuf,
    child: Option<Child>,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Now>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// The file extension of what catalog:modSound sends back (vsnd.rs Playable mime).
pub fn extension_for_mime(mime: &str) -> &'static str {
    match mime {
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/ogg" => "ogg",
        _ => "wav",
    }
}

/// The first of the system's players that is installed, with the arguments before the file.
#[cfg(any(not(windows), test))]
pub fn pick_player<'a>(has: &dyn Fn(&str) -> bool, candidates: &'a [&'a str]) -> Option<&'a str> {
    candidates.iter().copied().find(|c| has(c))
}

#[cfg(target_os = "macos")]
const PLAYERS: &[&str] = &["afplay"];

#[cfg(all(not(windows), not(target_os = "macos")))]
const PLAYERS: &[&str] = &["pw-play", "paplay", "aplay"];

#[cfg(not(windows))]
fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|d| d.join(name).is_file())
}

/// Plays `bytes` (a whole wav or mp3 file) under `tag`; whatever played before stops.
pub fn play(tag: &str, bytes: &[u8], ext: &str) -> Result<(), String> {
    stop();
    let file = std::env::temp_dir().join(format!("d2mm-sound-{}.{ext}", std::process::id()));
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = play_file(tag, &file) {
        let _ = std::fs::remove_file(&file);
        return Err(e);
    }
    Ok(())
}

/// Plays a file that is already on the disk; it is left alone when the sound ends.
pub fn play_file(tag: &str, path: &Path) -> Result<(), String> {
    stop();
    start(path).map(|child| *lock() = Some(Now { tag: tag.to_string(), file: path.to_path_buf(), child }))
}

/// The tag the sound heard now was started with: which row of a list is playing.
pub fn playing_tag() -> Option<String> {
    let tag = lock().as_ref().map(|n| n.tag.clone())?;
    playing().then_some(tag)
}

/// Stops the sound, if one plays, and takes its temporary file away.
pub fn stop() {
    let Some(mut now) = lock().take() else { return };
    #[cfg(windows)]
    {
        let _ = mci("stop d2mm");
        let _ = mci("close d2mm");
    }
    if let Some(c) = now.child.as_mut() {
        let _ = c.kill();
        let _ = c.wait();
    }
    if now.file.file_name().is_some_and(|n| n.to_string_lossy().starts_with("d2mm-sound-")) {
        let _ = std::fs::remove_file(&now.file);
    }
}

/// Whether a sound is still being heard.
pub fn playing() -> bool {
    let mut g = lock();
    let Some(now) = g.as_mut() else { return false };
    #[cfg(windows)]
    {
        let _ = &now;
        mci("status d2mm mode").is_ok_and(|m| m == "playing")
    }
    #[cfg(not(windows))]
    {
        now.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
}

#[cfg(windows)]
#[link(name = "winmm")]
unsafe extern "system" {
    fn mciSendStringW(command: *const u16, answer: *mut u16, len: u32, callback: isize) -> u32;
}

/// One MCI command and what it answers.
#[cfg(windows)]
fn mci(command: &str) -> Result<String, u32> {
    let wide: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
    let mut out = [0u16; 128];
    // SAFETY: both buffers live through the call and the answer's length is passed with it
    let code = unsafe { mciSendStringW(wide.as_ptr(), out.as_mut_ptr(), out.len() as u32, 0) };
    if code != 0 {
        return Err(code);
    }
    let n = out.iter().position(|&c| c == 0).unwrap_or(out.len());
    Ok(String::from_utf16_lossy(&out[..n]))
}

#[cfg(windows)]
fn start(path: &Path) -> Result<Option<Child>, String> {
    let _ = mci("close d2mm");
    let quoted = path.display().to_string().replace('"', "");
    mci(&format!("open \"{quoted}\" type mpegvideo alias d2mm")).map_err(|c| format!("winmm {c}"))?;
    mci("play d2mm").map_err(|c| format!("winmm {c}"))?;
    Ok(None)
}

#[cfg(not(windows))]
fn start(path: &Path) -> Result<Option<Child>, String> {
    let player = pick_player(&on_path, PLAYERS).ok_or_else(|| "no sound player installed".to_string())?;
    std::process::Command::new(player)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(Some)
        .map_err(|e| e.to_string())
}

/// The sound of a clip, with a place in it: paused, moved, silenced, going round. Windows' own media
/// player, which also reads an mp4's sound; dropping it lets go of the file.
#[cfg(windows)]
pub struct Track(windows::Media::Playback::MediaPlayer);

#[cfg(windows)]
impl Track {
    pub fn open(path: &Path) -> Result<Track, String> {
        use windows::Foundation::Uri;
        use windows::Media::Core::MediaSource;
        let made = || -> windows::core::Result<Track> {
            let player = windows::Media::Playback::MediaPlayer::new()?;
            // no tile of its own among the system's media keys
            player.CommandManager()?.SetIsEnabled(false)?;
            player.SetIsLoopingEnabled(true)?;
            player.SetAutoPlay(false)?;
            let url = format!("file:///{}", path.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('#', "%23"));
            player.SetSource(&MediaSource::CreateFromUri(&Uri::CreateUri(&url.into())?)?)?;
            Ok(Track(player))
        };
        made().map_err(|e| e.message())
    }

    pub fn play(&self, on: bool) {
        let _ = if on { self.0.Play() } else { self.0.Pause() };
    }

    pub fn mute(&self, on: bool) {
        let _ = self.0.SetIsMuted(on);
    }

    pub fn seek(&self, to: f64) {
        let _ = self.0.PlaybackSession().and_then(|s| s.SetPosition(windows::Foundation::TimeSpan { Duration: (to * 1e7) as i64 }));
    }

    /// In seconds; None until the file is open.
    pub fn at(&self) -> Option<f64> {
        self.length()?;
        Some(self.0.PlaybackSession().ok()?.Position().ok()?.Duration as f64 / 1e7)
    }

    pub fn length(&self) -> Option<f64> {
        let long = self.0.PlaybackSession().ok()?.NaturalDuration().ok()?.Duration;
        (long > 0).then_some(long as f64 / 1e7)
    }
}

#[cfg(windows)]
impl Drop for Track {
    fn drop(&mut self) {
        let _ = self.0.Pause();
        let _ = self.0.Close();
    }
}

/// Elsewhere the system's players only play and stop: a pause starts the sound over, and the bar
/// follows the picture.
#[cfg(not(windows))]
pub struct Track(PathBuf);

#[cfg(not(windows))]
impl Track {
    pub fn open(path: &Path) -> Result<Track, String> {
        pick_player(&on_path, PLAYERS).ok_or("no sound player installed")?;
        Ok(Track(path.to_path_buf()))
    }

    pub fn play(&self, on: bool) {
        if !on {
            stop();
        } else if let Err(e) = play_file("clip", &self.0) {
            log::warn!("preview sound: {e}");
        }
    }

    pub fn mute(&self, on: bool) {
        if on {
            stop();
        }
    }

    pub fn seek(&self, _: f64) {}

    pub fn at(&self) -> Option<f64> {
        None
    }

    pub fn length(&self) -> Option<f64> {
        None
    }
}

#[cfg(not(windows))]
impl Drop for Track {
    fn drop(&mut self) {
        stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_gives_the_extension_a_player_goes_by() {
        assert_eq!(extension_for_mime("audio/mpeg"), "mp3");
        assert_eq!(extension_for_mime("audio/wav"), "wav");
        assert_eq!(extension_for_mime("audio/ogg"), "ogg");
    }

    #[test]
    fn the_first_installed_player_wins() {
        let has = |n: &str| n == "paplay" || n == "aplay";
        assert_eq!(pick_player(&has, &["pw-play", "paplay", "aplay"]), Some("paplay"));
        assert_eq!(pick_player(&|_| false, &["pw-play"]), None);
    }

    #[test]
    fn nothing_plays_before_a_sound_starts() {
        assert!(!playing());
    }
}
