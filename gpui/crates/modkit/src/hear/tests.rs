use std::f64::consts::PI;

use super::{best_match, best_pitch, pitched, read_wav, resample, HEARD, HEARD_AT_A_PITCH, RATE};

fn chirp(seconds: usize, from: f64, to: f64) -> Vec<f32> {
    (0..seconds * RATE)
        .map(|i| {
            let t = i as f64 / RATE as f64;
            let s = seconds as f64;
            ((2.0 * PI * (from + (to - from) * t / s / 2.0) * t).sin() * 1.0_f64.min(4.0 * (s - t))) as f32
        })
        .collect()
}

fn noise(n: usize, level: f64, seed: &mut u64) -> Vec<f32> {
    (0..n)
        .map(|_| {
            *seed = (*seed * 1_103_515_245 + 12_345) % 2_147_483_648;
            ((*seed as f64 / 2_147_483_648.0 - 0.5) * 2.0 * level) as f32
        })
        .collect()
}

fn make_wav(samples: &[f32], rate: u32, channels: u16, bits: u16) -> Vec<u8> {
    let step = (bits / 8) as usize;
    let mut data = Vec::with_capacity(samples.len() * channels as usize * step);
    for &v in samples {
        for _ in 0..channels {
            if bits == 32 {
                data.extend_from_slice(&v.to_le_bytes());
            } else {
                let s = (f64::from(v) * 32767.0).round() as i16;
                data.extend_from_slice(&s.to_le_bytes());
            }
        }
    }
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&(if bits == 32 { 3u16 } else { 1u16 }).to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * step as u32).to_le_bytes());
    out.extend_from_slice(&(channels * step as u16).to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

#[test]
fn sound_quieter_under_noise_is_found_where_it_starts() {
    let mut seed = 7u64;
    let sound = chirp(1, 300.0, 1800.0);
    let mut recording = noise(6 * RATE, 0.15, &mut seed);
    let offset = (2.5 * RATE as f64) as usize;
    for (i, &v) in sound.iter().enumerate() {
        recording[offset + i] += v * 0.4;
    }
    let m = best_match(&sound, &recording);
    assert!(m.score >= HEARD, "score {}", m.score);
    assert!((m.at - 2.5).abs() < 0.01, "at {}", m.at);
}

#[test]
fn another_sound_or_silence_is_not_matched() {
    let mut seed = 7u64;
    let mut recording = noise(6 * RATE, 0.05, &mut seed);
    for (i, &v) in chirp(1, 2000.0, 400.0).iter().enumerate() {
        recording[RATE + i] += v;
    }
    assert!(best_match(&chirp(1, 300.0, 1800.0), &recording).score < HEARD);
    assert_eq!(best_match(&chirp(1, 300.0, 1800.0), &vec![0.0; 4 * RATE]).score, 0.0, "silence matches nothing");
}

#[test]
fn wav_formats_resample_to_same_rate() {
    let tone_48: Vec<f32> = (0..48000).map(|i| ((2.0 * PI * 440.0 * i as f64 / 48000.0).sin() * 0.5) as f32).collect();
    let stereo = read_wav(&make_wav(&tone_48, 48000, 2, 32)).unwrap();
    assert_eq!(stereo.rate, 48000);
    assert!((stereo.samples[100] - tone_48[100]).abs() < 1e-6);

    let tone_44: Vec<f32> = (0..44100).map(|i| ((2.0 * PI * 440.0 * i as f64 / 44100.0).sin() * 0.5) as f32).collect();
    let mono = read_wav(&make_wav(&tone_44, 44100, 1, 16)).unwrap();
    let rs_stereo = resample(&stereo);
    let rs_mono = resample(&mono);
    assert_eq!(rs_stereo.len(), RATE);
    assert_eq!(rs_mono.len(), RATE);
    assert!(best_match(&rs_mono[..RATE / 2], &rs_stereo).score > 0.95);
    assert!(read_wav(b"not a wav at all, not even close").unwrap_err().contains("not a WAV"));
}

#[test]
fn a_sound_the_game_played_higher_is_found_with_its_pitch() {
    let mut seed = 7u64;
    let sound = chirp(1, 300.0, 1800.0);
    let mut recording = noise(4 * RATE, 0.1, &mut seed);
    for (i, v) in pitched(&sound, 1.045).into_iter().enumerate() {
        recording[RATE + i] += v * 0.5;
    }
    assert!(best_match(&sound, &recording).score < HEARD);
    let (m, pitch) = best_pitch(&sound, &recording);
    assert!(m.score >= HEARD_AT_A_PITCH && (pitch - 1.045).abs() < 0.003, "{m:?} at {pitch}");
    assert!((m.at - 1.0).abs() < 0.01);
    let other = best_pitch(&chirp(1, 2500.0, 900.0), &recording).0;
    assert!(other.score < HEARD_AT_A_PITCH, "{other:?}");
}
