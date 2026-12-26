//! Unit tests for the pure picture, input, idle and WAV/recorder logic in `dota_bench::win`.
//! None of these touch the display, mouse, keyboard, Dota or the audio device.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use image::{Rgba, RgbaImage};

use super::super::hear;
use super::super::scene::Bar;
use super::elapsed_idle_seconds;
use super::input::{drag_step, key_scan_code, parse_drag_coords};
use super::picture::{
    crop_scaled, diff, find_bars, find_bars_default, frame_diffs, luma, make_sheet, pixel,
};
use super::record::{encode_wav_mono_16, mix_packet_to_mono_i16, Recorder};

const MANA: Rgba<u8> = Rgba([60, 120, 240, 255]);
const GREEN: Rgba<u8> = Rgba([50, 220, 50, 255]);
const RED: Rgba<u8> = Rgba([200, 30, 20, 255]);
const GREY: Rgba<u8> = Rgba([120, 120, 120, 255]);
const BG: Rgba<u8> = Rgba([15, 15, 15, 255]);

fn paint_bar(img: &mut RgbaImage, x0: u32, x1_incl: u32, mana_y: u32, health: Rgba<u8>) {
    for x in x0..=x1_incl {
        img.put_pixel(x, mana_y, MANA);
    }
    for y in (mana_y - 9)..=(mana_y - 3) {
        for x in x0..=x1_incl {
            img.put_pixel(x, y, health);
        }
    }
}

#[test]
fn find_bars_classifies_green_red_other_and_respects_margins() {
    let mut img = RgbaImage::from_pixel(600, 300, BG);
    // Inside default margins (left=290, top=60, bottom=900)
    paint_bar(&mut img, 320, 380, 100, GREEN);
    paint_bar(&mut img, 420, 480, 150, RED);
    paint_bar(&mut img, 350, 400, 220, GREY);
    // Outside margins: left < 290, top < 60 -> ignored by default margins
    paint_bar(&mut img, 100, 160, 120, GREEN);
    paint_bar(&mut img, 320, 380, 40, RED);

    let bars = find_bars_default(&img);
    assert_eq!(
        bars,
        vec![
            Bar {
                kind: "green".into(),
                x0: 320,
                x1: 380,
                y: 100,
                x: 350
            },
            Bar {
                kind: "red".into(),
                x0: 420,
                x1: 480,
                y: 150,
                x: 450
            },
            Bar {
                kind: "other".into(),
                x0: 350,
                x1: 400,
                y: 220,
                x: 375
            },
        ]
    );
}

#[test]
fn find_bars_gap_tolerance_min_length_and_overlap_dedup() {
    let mut img = RgbaImage::from_pixel(500, 200, BG);
    // 31 mana pixels (x = 50..=80 => end - start == 30) with a 2-pixel gap inside -> single bar
    paint_bar(&mut img, 50, 80, 40, GREEN);
    img.put_pixel(64, 40, BG);
    img.put_pixel(65, 40, BG);

    // Extra mana row at y = 43 (dy = 3 <= 4, like Dota's multi-pixel mana bar) -> deduplicated
    for x in 52..=82 {
        img.put_pixel(x, 43, MANA);
    }

    // Separate bar at y = 45 (dy = 5 > 4) with red health at y = 41..=42 (2/7 > 1/6 of its
    // health band 36..=42) so it does not overwrite the green bar's health band 31..=37.
    for y in 41..=42 {
        for x in 50..=80 {
            img.put_pixel(x, y, RED);
        }
    }
    for x in 50..=80 {
        img.put_pixel(x, 45, MANA);
    }

    // 30 mana pixels (x = 200..=229 => end - start == 29 < 30) -> too short, ignored
    paint_bar(&mut img, 200, 229, 80, GREEN);

    // Split by a 3-pixel gap into two short halves (each < 30) -> ignored
    paint_bar(&mut img, 300, 345, 80, RED);
    img.put_pixel(322, 80, BG);
    img.put_pixel(323, 80, BG);
    img.put_pixel(324, 80, BG);

    let bars = find_bars(&img, 0, 200, 0);
    assert_eq!(
        bars,
        vec![
            Bar {
                kind: "green".into(),
                x0: 50,
                x1: 80,
                y: 40,
                x: 65
            },
            Bar {
                kind: "red".into(),
                x0: 50,
                x1: 80,
                y: 45,
                x: 65
            },
        ]
    );
}

#[test]
fn pixel_reads_exact_rgb_and_rejects_out_of_bounds() {
    let mut img = RgbaImage::from_pixel(10, 8, BG);
    img.put_pixel(4, 3, Rgba([12, 134, 245, 255]));
    assert_eq!(pixel(&img, 4, 3).unwrap(), [12, 134, 245]);
    assert!(pixel(&img, -1, 0).is_err());
    assert!(pixel(&img, 10, 0).is_err());
    assert!(pixel(&img, 0, 8).is_err());
}

#[test]
fn luma_and_frame_diffs_match_burst_formula_and_rounding() {
    let black = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
    let white = RgbaImage::from_pixel(4, 4, Rgba([255, 255, 255, 255]));
    let mixed = RgbaImage::from_pixel(4, 4, Rgba([100, 150, 200, 255]));

    let expected_mixed = 0.114_f32 * 200.0 + 0.587_f32 * 150.0 + 0.299_f32 * 100.0;
    assert!((luma(&mixed)[0] - expected_mixed).abs() < 1e-5);
    assert_eq!(diff(&luma(&black), &luma(&black)), 0.0);
    assert!((diff(&luma(&black), &luma(&white)) - 255.0).abs() < 1e-4);

    let diffs = frame_diffs(&[black.clone(), black.clone(), mixed, white]);
    assert_eq!(diffs.len(), 3);
    assert_eq!(diffs[0], 0.0);
    assert_eq!(diffs[1], 140.75);
    assert_eq!(diffs[2], 114.25);
    assert!(frame_diffs(&[black]).is_empty());
}

#[test]
fn crop_scaled_dimensions_and_bounds() {
    let mut src = RgbaImage::from_pixel(100, 80, Rgba([10, 20, 30, 255]));
    for y in 20..60 {
        for x in 10..70 {
            src.put_pixel(x, y, Rgba([200, 100, 50, 255]));
        }
    }
    let out = crop_scaled(&src, 10, 20, 60, 40, 1.5).unwrap();
    assert_eq!(out.dimensions(), (90, 60));
    assert_eq!(*out.get_pixel(45, 30), Rgba([200, 100, 50, 255]));

    // Partial out-of-bounds crop fills outside area with transparent black instead of panicking.
    let edge = crop_scaled(&src, 80, 60, 40, 40, 1.0).unwrap();
    assert_eq!(edge.dimensions(), (40, 40));
    assert_eq!(*edge.get_pixel(0, 0), Rgba([10, 20, 30, 255]));
    assert_eq!(*edge.get_pixel(39, 39), Rgba([0, 0, 0, 0]));

    assert!(crop_scaled(&src, 0, 0, 0, 10, 1.0).is_err());
    assert!(crop_scaled(&src, 0, 0, 10, 10, 0.0).is_err());
}

#[test]
fn make_sheet_arranges_tiles_in_grid() {
    let f0 = RgbaImage::from_pixel(40, 20, Rgba([255, 0, 0, 255]));
    let f1 = RgbaImage::from_pixel(40, 20, Rgba([0, 255, 0, 255]));
    let f2 = RgbaImage::from_pixel(40, 20, Rgba([0, 0, 255, 255]));
    let f3 = RgbaImage::from_pixel(40, 20, Rgba([255, 255, 0, 255]));
    let f4 = RgbaImage::from_pixel(40, 20, Rgba([255, 0, 255, 255]));

    let sheet = make_sheet(&[f0, f1, f2, f3, f4], 4, 0.5).unwrap();
    // Cell is 20x10, 4 cols x 2 rows = 80x20.
    assert_eq!(sheet.dimensions(), (80, 20));
    assert_eq!(*sheet.get_pixel(10, 5), Rgba([255, 0, 0, 255]));
    assert_eq!(*sheet.get_pixel(30, 5), Rgba([0, 255, 0, 255]));
    assert_eq!(*sheet.get_pixel(50, 5), Rgba([0, 0, 255, 255]));
    assert_eq!(*sheet.get_pixel(70, 5), Rgba([255, 255, 0, 255]));
    assert_eq!(*sheet.get_pixel(10, 15), Rgba([255, 0, 255, 255]));
    // Unused cell in second row stays transparent.
    assert_eq!(*sheet.get_pixel(30, 15), Rgba([0, 0, 0, 0]));

    assert!(make_sheet(&[], 4, 0.5).is_err());
    assert!(make_sheet(&[RgbaImage::new(10, 10)], 0, 0.5).is_err());
}

#[test]
fn idle_elapsed_handles_tick_count_wraparound() {
    assert_eq!(elapsed_idle_seconds(50_000, 12_500), 37);
    assert_eq!(elapsed_idle_seconds(5_000, u32::MAX - 2_999), 8);
}

#[test]
fn input_scan_codes_and_drag_math() {
    assert_eq!(key_scan_code("q"), Some(0x10));
    assert_eq!(key_scan_code("Q"), Some(0x10));
    assert_eq!(key_scan_code("space"), Some(0x39));
    assert_eq!(key_scan_code("ESC"), Some(0x01));
    assert_eq!(key_scan_code("f1"), Some(0x3B));
    assert_eq!(key_scan_code("f2"), None);

    assert_eq!(
        parse_drag_coords("1160,540,710,540").unwrap(),
        [1160, 540, 710, 540]
    );
    assert!(parse_drag_coords("1,2,3").is_err());
    assert!(parse_drag_coords("a,b,c,d").is_err());

    assert_eq!(drag_step(1160, 710, 0, 30), 1160);
    assert_eq!(drag_step(1160, 710, 15, 30), 935);
    assert_eq!(drag_step(1160, 710, 30, 30), 710);
}

#[test]
fn wav_mixing_and_encoding_round_trip_with_hear() {
    // 2 frames of stereo 32-bit float: (0.5, 0.5) and (2.0, 2.0) clamped to 1.0
    let mut pkt = Vec::new();
    for s in [0.5_f32, 0.5, 2.0, 2.0] {
        pkt.extend_from_slice(&s.to_le_bytes());
    }
    let mut mono = Vec::new();
    mix_packet_to_mono_i16(&pkt, 2, 2, 8, 32, false, &mut mono);
    assert_eq!(mono, vec![16383, 32767]);

    // Silent packet appends zeros without reading bytes.
    mix_packet_to_mono_i16(&[], 3, 2, 8, 32, true, &mut mono);
    assert_eq!(mono, vec![16383, 32767, 0, 0, 0]);

    // 16-bit PCM stereo packet: (-16384, 16384) -> 0
    let mut pkt16 = Vec::new();
    pkt16.extend_from_slice(&(-16384_i16).to_le_bytes());
    pkt16.extend_from_slice(&16384_i16.to_le_bytes());
    mix_packet_to_mono_i16(&pkt16, 1, 2, 4, 16, false, &mut mono);
    assert_eq!(mono[5], 0);

    let wav_bytes = encode_wav_mono_16(48_000, &mono);
    assert_eq!(&wav_bytes[0..4], b"RIFF");
    assert_eq!(&wav_bytes[8..12], b"WAVE");
    assert_eq!(wav_bytes.len(), 44 + mono.len() * 2);

    let parsed = hear::read_wav(&wav_bytes).unwrap();
    assert_eq!(parsed.rate, 48_000);
    assert_eq!(parsed.samples.len(), mono.len());
    assert!((parsed.samples[0] - 16383.0 / 32768.0).abs() < 1e-5);
    assert!((parsed.samples[1] - 32767.0 / 32768.0).abs() < 1e-5);
}

#[test]
fn recorder_stop_and_join_stops_thread_promptly() {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let stopped_cleanly = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&stopped_cleanly);
    let handle = thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(5));
        }
        done.store(true, Ordering::SeqCst);
        Ok("48000 Hz, 0.1 s".to_string())
    });
    let rec = Recorder::new(stop, handle);
    let summary = rec.stop_and_join().unwrap();
    assert_eq!(summary, "48000 Hz, 0.1 s");
    assert!(stopped_cleanly.load(Ordering::SeqCst));
}

#[test]
fn guard_stops_recorder_on_finish() {
    use super::super::guard::BenchGuard;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let exited = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&exited);
    let handle = thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(5));
        }
        done.store(true, Ordering::SeqCst);
        Ok(String::new())
    });
    let guard = BenchGuard::isolated();
    guard.set_recorder(Recorder::new(stop, handle));
    let mut sink = Vec::new();
    guard.finish(&mut sink).unwrap();
    assert!(exited.load(Ordering::SeqCst));
}
