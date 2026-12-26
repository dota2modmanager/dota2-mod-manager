//! `mm-ci hear <sound.wav> <recording.wav>`: whether a sound was heard. The sound a mod puts on an
//! ability is looked for in what the game played while it was cast, which
//! `gpui/tools/live/dota/run.py --sound` records. Both are brought to mono at
//! 8 kHz and the sound slides along the recording; at each place the match is the normalised
//! cross-correlation, 1 for the same wave and near 0 for an unrelated one. The game mixes,
//! attenuates and plays other sounds over it, so a match is judged against a threshold that was
//! measured, not by ear: the sound a mod brings scores well above the stock one it replaced.

use std::f64::consts::PI;
use std::path::Path;

use mm_core::js;
use serde_json::{json, Value};

use crate::game::{read_file, resolve};
use crate::Out;

#[cfg(test)]
mod tests;

pub const RATE: usize = 8000;
/// Over this, the sound is in the recording (measured 2026-11-03, see the tests).
pub const HEARD: f64 = 0.35;

#[derive(Debug, Clone)]
pub struct Wav {
    pub rate: u32,
    pub samples: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    pub score: f64,
    pub at: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HearResult {
    pub score: f64,
    pub at: f64,
    pub heard: bool,
}

impl HearResult {
    pub fn to_json(&self) -> Value {
        json!({ "score": self.score, "at": self.at, "heard": self.heard })
    }
}

fn u16_le(buf: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(buf.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(buf: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(at..at + 4)?.try_into().ok()?))
}

fn i16_le(buf: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes(buf.get(at..at + 2)?.try_into().ok()?))
}

fn i32_le(buf: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(buf.get(at..at + 4)?.try_into().ok()?))
}

fn f32_le(buf: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(buf.get(at..at + 4)?.try_into().ok()?))
}

fn i24_le(buf: &[u8], at: usize) -> Option<i32> {
    let b = buf.get(at..at + 3)?;
    let v = (b[0] as i32) | ((b[1] as i32) << 8) | ((b[2] as i32) << 16);
    Some(if v & 0x80_0000 != 0 {
        v | !0xff_ffff
    } else {
        v
    })
}

struct Fmt {
    tag: u16,
    channels: u16,
    rate: u32,
    bits: u16,
}

/// A WAV's samples as mono floats at its own rate: PCM 8/16/24/32 or float 32, any channels.
pub fn read_wav(buf: &[u8]) -> Result<Wav, String> {
    if buf.len() < 12 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut at = 12usize;
    let mut fmt: Option<Fmt> = None;
    while at + 8 <= buf.len() {
        let id = &buf[at..at + 4];
        let size = u32_le(buf, at + 4).unwrap_or(0) as usize;
        let body = at + 8;
        if id == b"fmt " && body + 16 <= buf.len() {
            fmt = Some(Fmt {
                tag: u16_le(buf, body).unwrap_or(0),
                channels: u16_le(buf, body + 2).unwrap_or(0),
                rate: u32_le(buf, body + 4).unwrap_or(0),
                bits: u16_le(buf, body + 14).unwrap_or(0),
            });
        }
        if id == b"data" {
            if let Some(f) = &fmt {
                let tag = if f.tag == 0xfffe {
                    if f.bits == 32 {
                        3
                    } else {
                        1
                    }
                } else {
                    f.tag
                };
                let step = (f.bits / 8) as usize;
                let channels = f.channels as usize;
                if channels == 0 || !matches!(step, 1..=4) || (tag == 3 && step != 4) {
                    return Err(format!(
                        "unsupported WAV format: tag {}, {} ch, {} bits",
                        f.tag, f.channels, f.bits
                    ));
                }
                let avail = size.min(buf.len().saturating_sub(body));
                let frames = avail / (step * channels);
                let mut out = Vec::with_capacity(frames);
                for frame in 0..frames {
                    let mut sum = 0.0_f64;
                    for ch in 0..channels {
                        let p = body + (frame * channels + ch) * step;
                        let sample = if tag == 3 {
                            f32_le(buf, p).unwrap_or(0.0) as f64
                        } else if step == 2 {
                            i16_le(buf, p).unwrap_or(0) as f64 / 32768.0
                        } else if step == 1 {
                            (buf[p] as f64 - 128.0) / 128.0
                        } else if step == 3 {
                            i24_le(buf, p).unwrap_or(0) as f64 / 8_388_608.0
                        } else {
                            i32_le(buf, p).unwrap_or(0) as f64 / 2_147_483_648.0
                        };
                        sum += sample;
                    }
                    out.push((sum / channels as f64) as f32);
                }
                return Ok(Wav {
                    rate: f.rate,
                    samples: out,
                });
            }
        }
        let next = body.saturating_add(size).saturating_add(size & 1);
        if next <= at {
            break;
        }
        at = next;
    }
    Err("a WAV with no data".into())
}

/// To RATE by averaging each output sample's span of input: crude, and enough to compare.
pub fn resample(wav: &Wav) -> Vec<f32> {
    if wav.rate == 0 || wav.samples.is_empty() {
        return Vec::new();
    }
    let ratio = wav.rate as f64 / RATE as f64;
    let out_len = (wav.samples.len() as f64 / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let a = (i as f64 * ratio).floor() as usize;
        let b = (a + 1)
            .max(((i + 1) as f64 * ratio).floor() as usize)
            .min(wav.samples.len());
        if a >= b {
            out.push(0.0);
            continue;
        }
        let s: f64 = wav.samples[a..b].iter().map(|&v| v as f64).sum();
        out.push((s / (b - a) as f64) as f32);
    }
    out
}

fn fft(re: &mut [f64], im: &mut [f64], invert: bool) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = (2.0 * PI / len as f64) * if invert { -1.0 } else { 1.0 };
        let wr = ang.cos();
        let wi = ang.sin();
        let half = len / 2;
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half];
                let v_im = im[i + k + half];
                let ar = v_re * cr - v_im * ci;
                let ai = v_re * ci + v_im * cr;
                re[i + k + half] = u_re - ar;
                im[i + k + half] = u_im - ai;
                re[i + k] = u_re + ar;
                im[i + k] = u_im + ai;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
    if invert {
        let inv = n as f64;
        for i in 0..n {
            re[i] /= inv;
            im[i] /= inv;
        }
    }
}

/// The best match of `sound` in `recording` (both at RATE): its score, and where it starts in
/// seconds. The sound's quiet tail is cut first, so a long fade does not water the match down.
pub fn best_match(sound: &[f32], recording: &[f32]) -> Match {
    let mut end = sound.len();
    let peak = sound.iter().fold(0.0_f64, |m, &v| m.max((v as f64).abs()));
    while end > RATE / 10 && (sound[end - 1] as f64).abs() < peak * 0.02 {
        end -= 1;
    }
    let t = &sound[..end];
    if t.is_empty() || t.len() > recording.len() || peak == 0.0 {
        return Match {
            score: 0.0,
            at: 0.0,
        };
    }
    let mut n = 1usize;
    while n < recording.len() + t.len() {
        n <<= 1;
    }
    let mut ar = vec![0.0_f64; n];
    let mut ai = vec![0.0_f64; n];
    let mut br = vec![0.0_f64; n];
    let mut bi = vec![0.0_f64; n];
    for (i, &v) in recording.iter().enumerate() {
        ar[i] = v as f64;
    }
    for i in 0..t.len() {
        br[i] = t[t.len() - 1 - i] as f64;
    }
    fft(&mut ar, &mut ai, false);
    fft(&mut br, &mut bi, false);
    for i in 0..n {
        let r = ar[i] * br[i] - ai[i] * bi[i];
        ai[i] = ar[i] * bi[i] + ai[i] * br[i];
        ar[i] = r;
    }
    fft(&mut ar, &mut ai, true);
    let t_norm = t
        .iter()
        .map(|&v| (v as f64) * (v as f64))
        .sum::<f64>()
        .sqrt();
    if t_norm == 0.0 {
        return Match {
            score: 0.0,
            at: 0.0,
        };
    }
    let mut energy = vec![0.0_f64; recording.len() + 1];
    for (i, &v) in recording.iter().enumerate() {
        let vf = v as f64;
        energy[i + 1] = energy[i] + vf * vf;
    }
    let mut best = Match {
        score: 0.0,
        at: 0.0,
    };
    for k in 0..=recording.len() - t.len() {
        let e = energy[k + t.len()] - energy[k];
        if e <= 1e-9 {
            continue;
        }
        let score = ar[k + t.len() - 1] / (t_norm * e.sqrt());
        if score > best.score {
            best = Match {
                score,
                at: k as f64 / RATE as f64,
            };
        }
    }
    best
}

/// The verdict: the sound's best match in a recording, and whether it was heard.
pub fn hear(sound_file: &Path, recording_file: &Path) -> Result<HearResult, String> {
    let sound = resample(&read_wav(&read_file(sound_file)?)?);
    let recording = resample(&read_wav(&read_file(recording_file)?)?);
    let m = best_match(&sound, &recording);
    Ok(HearResult {
        score: js::round(m.score * 1000.0) / 1000.0,
        at: js::round(m.at * 100.0) / 100.0,
        heard: m.score >= HEARD,
    })
}

/// Prints the verdict; a sound that was not heard ends with 1.
pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let [sound, recording] = args else {
        return Err("usage: hear <sound.wav> <recording.wav>".into());
    };
    let result = hear(Path::new(&resolve(sound)), Path::new(&resolve(recording)))?;
    tell!(out, "{}", result.to_json());
    Ok(u8::from(!result.heard))
}
