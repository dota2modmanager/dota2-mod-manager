//! Compiled sounds (.vsnd_c) as something a webview plays: the catalog's mod window lets a player
//! hear a sound mod before it goes in (catalog/mod_sounds.rs).
//!
//! A compiled sound is a resource whose audio sits after the resource itself: from the offset
//! the header gives as the file's size, as many bytes as the sound's info says it streams. That
//! info is in one of two places. Sounds compiled since 2023 (resource version 5) leave DATA empty
//! and keep it as KV3 in a CTRL block, `m_vSound` with `m_nFormat` "MP3", "PCM16" or "PCM8".
//! Older ones (versions 0 to 4) keep it as a struct in DATA: version 4 opens with the rate (u16),
//! the format (u8: PCM16, PCM8, MP3, ADPCM) and the channels (u8); 0 to 3 with one u32 of bit
//! fields (type in bits 0-1: AAC, WAV, MP3; bits per sample in 2-6; channels in 7-8; the wave
//! format in 12-13: PCM 1, ADPCM 2; the rate in 14-29). After that the loop start, the sample
//! count, the duration (f32), a sentence pointer, the header array (offset from itself, size) and
//! the streamed size. The layout follows ValveResourceFormat's Sound.cs (MIT).
//!
//! MP3 is handed over as it is. PCM gets a WAV header in front. ADPCM is refused: no webview plays
//! it, and none of 150 catalog sound mods measured on 2026-11-29 (1 198 sounds) uses it, so a decoder
//! for it would be code no file exercises. AAC is what the engine plays as 16-bit PCM, and so does
//! this file, as Sound.cs does.

use crate::resource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Pcm8,
    Pcm16,
    Mp3,
    Adpcm,
}

/// What a compiled sound says about itself, and where its audio is.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub codec: Codec,
    pub rate: u32,
    pub channels: u32,
    pub seconds: f64,
    /// the audio's bytes in the file
    pub start: usize,
    pub len: usize,
}

/// A sound as the page plays it.
#[derive(Debug, Clone, PartialEq)]
pub struct Playable {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    pub seconds: f64,
    /// every sample is zero: a mod that takes a sound away (silent footsteps) ships one of these
    pub silent: bool,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn bits(v: u32, from: u32, n: u32) -> u32 {
    (v >> from) & ((1 << n) - 1)
}

const SHORT: &str = "the sound's info is cut short";

/// A whole number of the sound's KV3, when it is one that fits: CTRL is the mod author's file, and a
/// NaN, a negative or a 1e19 there must be an error, not a size that wraps.
fn whole(n: f64, most: f64) -> Option<u64> {
    (n.is_finite() && (0.0..=most).contains(&n)).then_some(n as u64)
}

/// The most a webview plays: past these the WAV header's own sums would not fit in its u32s.
const MOST_RATE: u32 = 384_000;
const MOST_CHANNELS: u32 = 8;

/// The sound's info out of the DATA struct of versions 0 to 4.
fn info_of_struct(d: &[u8], version: u16) -> Result<(Codec, u32, u32, f64, usize), String> {
    let short = || SHORT.to_string();
    let (codec, rate, channels) = if version >= 4 {
        let codec = match d.get(2).ok_or_else(short)? {
            0 => Codec::Pcm16,
            1 => Codec::Pcm8,
            2 => Codec::Mp3,
            3 => Codec::Adpcm,
            n => return Err(format!("unknown sound format {n}")),
        };
        (codec, u32::from(u16_at(d, 0).ok_or_else(short)?), u32::from(*d.get(3).ok_or_else(short)?))
    } else {
        let packed = u32_at(d, 0).ok_or_else(short)?;
        let codec = match (bits(packed, 0, 2), bits(packed, 12, 2), bits(packed, 2, 5)) {
            (2, _, _) => Codec::Mp3,
            (1, 2, _) => Codec::Adpcm,
            (1, _, 8) => Codec::Pcm8,
            (1, _, _) | (0, _, _) => Codec::Pcm16,
            (t, _, _) => return Err(format!("unknown sound type {t}")),
        };
        (codec, bits(packed, 14, 16), bits(packed, 7, 2))
    };
    let seconds = f64::from(f32::from_le_bytes(d.get(12..16).ok_or_else(short)?.try_into().map_err(|_| short())?));
    let streamed = u32_at(d, 28).ok_or_else(short)? as usize;
    Ok((codec, rate, channels, seconds, streamed))
}

/// The sound's info out of the CTRL block of version 5.
fn info_of_ctrl(ctrl: &[u8]) -> Result<(Codec, u32, u32, f64, usize), String> {
    let kv = crate::kv3::read(ctrl).map_err(|e| e.to_string())?;
    let sound = kv.root.get("m_vSound").ok_or("no m_vSound in the sound's CTRL")?;
    let num = |k: &str| sound.get(k).and_then(|n| kv.number_of(n));
    let codec = match sound.get("m_nFormat").and_then(|n| n.as_str()) {
        Some("MP3") => Codec::Mp3,
        Some("PCM16") => Codec::Pcm16,
        Some("PCM8") => Codec::Pcm8,
        Some("ADPCM") => Codec::Adpcm,
        f => return Err(format!("unknown sound format {}", f.unwrap_or("(none)"))),
    };
    let rate =
        whole(num("m_nRate").ok_or("no m_nRate")?, f64::from(u32::MAX)).ok_or("a rate that is no number")? as u32;
    let channels =
        whole(num("m_nChannels").unwrap_or(1.0), f64::from(u32::MAX)).ok_or("channels that are no number")? as u32;
    let seconds = num("m_flDuration").unwrap_or(0.0);
    let streamed = whole(num("m_nStreamingSize").ok_or("no m_nStreamingSize")?, f64::from(u32::MAX))
        .ok_or("a streamed size that is no number")? as usize;
    Ok((codec, rate, channels, seconds, streamed))
}

/// What the sound is and where its audio lies; an error for a file that is not a compiled sound
/// or whose audio runs past its end.
pub fn info(file: &[u8]) -> Result<Info, String> {
    let header = u32_at(file, 0).ok_or("not a compiled resource")? as usize;
    let version = u16_at(file, 6).ok_or("not a compiled resource")?;
    let blocks = resource::blocks(file).map_err(|e| e.to_string())?;
    let ctrl = blocks.iter().find(|b| b.name == "CTRL");
    let data = blocks.iter().find(|b| b.name == "DATA");
    let (codec, rate, channels, seconds, streamed) = match (ctrl, data) {
        (Some(c), _) => info_of_ctrl(
            c.at.checked_add(c.size).and_then(|e| file.get(c.at..e)).ok_or("the CTRL block runs past the end")?,
        )?,
        (None, Some(d)) if d.size > 0 => info_of_struct(
            d.at.checked_add(d.size).and_then(|e| file.get(d.at..e)).ok_or("the DATA block runs past the end")?,
            version,
        )?,
        _ => return Err("not a compiled sound".into()),
    };
    if header.checked_add(streamed).is_none_or(|end| end > file.len()) {
        return Err("the sound's audio runs past the end of the file".into());
    }
    if rate > MOST_RATE || channels > MOST_CHANNELS {
        return Err(format!("{rate} Hz in {channels} channels is not a sound a webview plays"));
    }
    Ok(Info { codec, rate, channels, seconds, start: header, len: streamed })
}

/// A WAV of PCM samples as they lie.
pub fn wav(pcm: &[u8], rate: u32, channels: u32, bits: u32) -> Vec<u8> {
    // info() keeps both within these; a caller that does not gets a header that still adds up
    let channels = channels.clamp(1, MOST_CHANNELS);
    let rate = rate.min(MOST_RATE);
    let align = channels * bits / 8;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(pcm.len() as u32)).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(channels as u16).to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * align).to_le_bytes());
    out.extend_from_slice(&(align as u16).to_le_bytes());
    out.extend_from_slice(&(bits as u16).to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// The sound as a file the page plays, or why it cannot be one.
pub fn playable(file: &[u8]) -> Result<Playable, String> {
    let i = info(file)?;
    let audio = &file[i.start..i.start + i.len];
    let seconds = if i.seconds.is_finite() && i.seconds > 0.0 { i.seconds } else { 0.0 };
    match i.codec {
        Codec::Mp3 => Ok(Playable { mime: "audio/mpeg", bytes: audio.to_vec(), seconds, silent: false }),
        Codec::Pcm16 => Ok(Playable {
            mime: "audio/wav",
            bytes: wav(audio, i.rate, i.channels, 16),
            seconds,
            silent: audio.iter().all(|b| *b == 0),
        }),
        // 8-bit PCM is unsigned: its silence is 0x80
        Codec::Pcm8 => Ok(Playable {
            mime: "audio/wav",
            bytes: wav(audio, i.rate, i.channels, 8),
            seconds,
            silent: audio.iter().all(|b| *b == 0x80),
        }),
        Codec::Adpcm => Err("ADPCM".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A resource of one block and `audio` after it, as the compiler lays a sound out.
    fn resource_of(version: u16, block: &str, data: &[u8], audio: &[u8]) -> Vec<u8> {
        let mut f = vec![0u8; 16];
        f[4..6].copy_from_slice(&12u16.to_le_bytes());
        f[6..8].copy_from_slice(&version.to_le_bytes());
        f[8..12].copy_from_slice(&8u32.to_le_bytes());
        f[12..16].copy_from_slice(&1u32.to_le_bytes());
        f.extend_from_slice(block.as_bytes());
        // the block's offset counts from where the offset itself is (byte 20)
        f.extend_from_slice(&8u32.to_le_bytes());
        f.extend_from_slice(&(data.len() as u32).to_le_bytes());
        f.extend_from_slice(data);
        let header = f.len() as u32;
        f[0..4].copy_from_slice(&header.to_le_bytes());
        f.extend_from_slice(audio);
        f
    }

    /// The DATA struct: the format part, then loop start, samples, duration, sentence, header
    /// array, streamed size.
    fn data_struct(head: [u8; 4], seconds: f32, streamed: u32) -> Vec<u8> {
        let mut d = head.to_vec();
        d.extend_from_slice(&(-1i32).to_le_bytes());
        d.extend_from_slice(&100u32.to_le_bytes());
        d.extend_from_slice(&seconds.to_le_bytes());
        d.extend_from_slice(&[0u8; 12]);
        d.extend_from_slice(&streamed.to_le_bytes());
        d.extend_from_slice(&[0u8; 12]);
        d
    }

    /// An older KV3 block, stored as it is: the strings, then the tree on one stream.
    fn ctrl(format: &str, rate: i32, channels: i32, seconds: f64, streamed: i32) -> Vec<u8> {
        let names = ["m_vSound", "m_nFormat", "m_nRate", "m_nChannels", "m_flDuration", "m_nStreamingSize", format];
        let mut b = b"VKV\x03".to_vec();
        b.extend_from_slice(&[
            0x00, 0x05, 0x86, 0x1b, 0xd8, 0xf7, 0xc1, 0x40, 0xad, 0x82, 0x75, 0xa4, 0x82, 0x67, 0xe7, 0x14,
        ]);
        b.extend_from_slice(&[0u8; 16]);
        b.extend_from_slice(&(names.len() as i32).to_le_bytes());
        for n in names {
            b.extend_from_slice(n.as_bytes());
            b.push(0);
        }
        let int = |b: &mut Vec<u8>, name: i32, v: i32| {
            b.extend_from_slice(&name.to_le_bytes());
            b.push(11);
            b.extend_from_slice(&v.to_le_bytes());
        };
        b.push(9);
        b.extend_from_slice(&1i32.to_le_bytes());
        b.extend_from_slice(&0i32.to_le_bytes());
        b.push(9);
        b.extend_from_slice(&5i32.to_le_bytes());
        b.extend_from_slice(&1i32.to_le_bytes());
        b.push(6);
        b.extend_from_slice(&6i32.to_le_bytes());
        int(&mut b, 2, rate);
        int(&mut b, 3, channels);
        b.extend_from_slice(&4i32.to_le_bytes());
        b.push(5);
        b.extend_from_slice(&seconds.to_le_bytes());
        int(&mut b, 5, streamed);
        b
    }

    #[test]
    fn a_new_sound_reads_its_format_from_ctrl_and_mp3_comes_out_as_it_is() {
        let mp3 = [0xff, 0xf3, 0x70, 0xc0, 1, 2, 3, 4];
        let f = resource_of(5, "CTRL", &ctrl("MP3", 22050, 1, 0.5, mp3.len() as i32), &mp3);
        let i = info(&f).unwrap();
        assert_eq!((i.codec, i.rate, i.channels, i.len), (Codec::Mp3, 22050, 1, 8));
        let p = playable(&f).unwrap();
        assert_eq!((p.mime, p.bytes.as_slice(), p.seconds, p.silent), ("audio/mpeg", &mp3[..], 0.5, false));
    }

    #[test]
    fn pcm16_gets_a_wav_header_and_all_zero_samples_are_told_as_silence() {
        let pcm = [0u8; 40];
        let f = resource_of(5, "CTRL", &ctrl("PCM16", 44100, 2, 0.1, 40), &pcm);
        let p = playable(&f).unwrap();
        assert_eq!(p.mime, "audio/wav");
        assert!(p.silent);
        assert_eq!(&p.bytes[..4], b"RIFF");
        assert_eq!(u16_at(&p.bytes, 22), Some(2));
        assert_eq!(u32_at(&p.bytes, 24), Some(44100));
        assert_eq!(u32_at(&p.bytes, 28), Some(44100 * 4));
        assert_eq!(u32_at(&p.bytes, 40), Some(40));
        assert_eq!(p.bytes.len(), 44 + 40);
    }

    #[test]
    fn version_four_names_rate_format_and_channels_in_its_first_four_bytes() {
        let audio = [0xffu8, 0xfb, 9, 9];
        let rate = 44100u16.to_le_bytes();
        let f = resource_of(4, "DATA", &data_struct([rate[0], rate[1], 2, 2], 1.25, 4), &audio);
        let i = info(&f).unwrap();
        assert_eq!((i.codec, i.rate, i.channels, i.seconds, i.len), (Codec::Mp3, 44100, 2, 1.25, 4));
    }

    #[test]
    fn the_oldest_sounds_pack_theirs_into_bit_fields() {
        // WAV (1), 16 bits, 1 channel, PCM (1), 22050 Hz
        let packed: u32 = 1 | (16 << 2) | (1 << 7) | (1 << 12) | (22050 << 14);
        let pcm = [1u8, 0, 2, 0];
        let f = resource_of(1, "DATA", &data_struct(packed.to_le_bytes(), 0.0, 4), &pcm);
        let i = info(&f).unwrap();
        assert_eq!((i.codec, i.rate, i.channels), (Codec::Pcm16, 22050, 1));
        let p = playable(&f).unwrap();
        assert!(!p.silent);
        assert_eq!(&p.bytes[44..], &pcm);

        let mp3: u32 = 2 | (2 << 7) | (44100 << 14);
        assert_eq!(
            info(&resource_of(1, "DATA", &data_struct(mp3.to_le_bytes(), 0.0, 0), &[])).unwrap().codec,
            Codec::Mp3
        );
        let pcm8: u32 = 1 | (8 << 2) | (1 << 7) | (1 << 12) | (11025 << 14);
        let f = resource_of(1, "DATA", &data_struct(pcm8.to_le_bytes(), 0.0, 3), &[0x80, 0x80, 0x80]);
        assert!(playable(&f).unwrap().silent);
    }

    #[test]
    fn adpcm_and_broken_files_are_refused_never_a_panic() {
        let adpcm: u32 = 1 | (16 << 2) | (1 << 7) | (2 << 12) | (22050 << 14);
        assert_eq!(
            playable(&resource_of(1, "DATA", &data_struct(adpcm.to_le_bytes(), 0.0, 0), &[])).unwrap_err(),
            "ADPCM"
        );
        // audio said to be longer than what is there
        assert!(info(&resource_of(5, "CTRL", &ctrl("MP3", 22050, 1, 0.5, 99), &[1, 2])).is_err());
        assert!(info(&[]).is_err());
        assert!(info(b"not a resource at all, just some text").is_err());
        // every cut of a good file is an error or a sound, never a panic
        let f = resource_of(5, "CTRL", &ctrl("PCM16", 44100, 1, 0.1, 8), &[1u8; 8]);
        for n in 0..f.len() {
            let _ = playable(&f[..n]);
        }
    }

    #[test]
    fn numbers_a_mod_author_wrote_wrong_are_refused_never_a_wrapped_size() {
        let pcm = [1u8; 8];
        // a negative streamed size used to read as 0 bytes of audio, a negative rate as 0 Hz
        assert!(info(&resource_of(5, "CTRL", &ctrl("PCM16", 44100, 1, 0.1, -1), &pcm)).is_err());
        assert!(info(&resource_of(5, "CTRL", &ctrl("PCM16", -5, 1, 0.1, 8), &pcm)).is_err());
        // rate * block align and channels as u16 overflowed the WAV header
        assert!(playable(&resource_of(5, "CTRL", &ctrl("PCM16", i32::MAX, 1, 0.1, 8), &pcm)).is_err());
        assert!(playable(&resource_of(5, "CTRL", &ctrl("PCM16", 44100, i32::MAX, 0.1, 8), &pcm)).is_err());
        assert!(playable(&resource_of(5, "CTRL", &ctrl("PCM16", 44100, 2, 0.1, 8), &pcm)).is_ok());
        // a caller that skips info() still gets a header whose byte rate adds up
        let w = wav(&pcm, u32::MAX, 1000, 16);
        assert_eq!(u32::from_le_bytes(w[28..32].try_into().unwrap()), MOST_RATE * MOST_CHANNELS * 2);
    }
}
