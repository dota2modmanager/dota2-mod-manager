//! Pure UTC date parsing, formatting and JS-compatible numeric helpers.

pub const HOUR_MS: f64 = 3_600_000.0;
pub const DAY_MS: f64 = 24.0 * HOUR_MS;

/// Match JS `Math.round`: halves round toward +Infinity.
pub fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

pub fn hours_since(when: &str, now_ms: f64) -> f64 {
    (now_ms - parse_date_ms(when)) / HOUR_MS
}

pub fn fmt_age(hours: f64) -> String {
    if !hours.is_finite() {
        return "ever".into();
    }
    if hours < 48.0 {
        return format!("{} hours", js_round(hours).max(1));
    }
    format!("{} days", js_round(hours / 24.0))
}

pub fn fmt_interval(hours: f64) -> String {
    if hours < 1.0 {
        return format!("{} minutes", js_round(hours * 60.0));
    }
    if hours == 24.0 {
        return "day".into();
    }
    if hours == 168.0 {
        return "week".into();
    }
    if hours < 24.0 {
        return format!("{hours} hours");
    }
    format!("{} days", js_round(hours / 24.0))
}

/// True iff `s` is strictly `YYYY-MM-DD` (ASCII digits).
pub fn is_yyyy_mm_dd(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
}

/// UTF-16 code unit count, matching JS `String.prototype.length`.
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Parse an ISO-8601 date (`YYYY-MM-DD`) or timestamp (`YYYY-MM-DDTHH:MM:SS[.fff](Z|±HH:MM)`)
/// into UTC epoch milliseconds, or `NaN` if invalid — matching JS `Date.parse`.
pub fn parse_date_ms(s: &str) -> f64 {
    parse_date_ms_opt(s.trim()).unwrap_or(f64::NAN)
}

fn parse_digits(b: &[u8]) -> Option<u32> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(b).ok()?.parse::<u32>().ok()
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(m);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// UTC `(year, month, day)` from days since 1970-01-01 (Howard Hinnant's algorithm).
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    (y, m as u32, d as u32)
}

fn parse_date_ms_opt(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = i64::from(parse_digits(&b[0..4])?);
    let month = parse_digits(&b[5..7])?;
    let day = parse_digits(&b[8..10])?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if b.len() == 10 {
        return Some((days * 86_400_000) as f64);
    }
    if b[10] != b'T' && b[10] != b't' && b[10] != b' ' {
        return None;
    }
    let rest = &b[11..];
    if rest.len() < 5 || rest[2] != b':' {
        return None;
    }
    let hour = parse_digits(&rest[0..2])?;
    let min = parse_digits(&rest[3..5])?;
    if hour > 24 || min > 59 {
        return None;
    }
    let mut pos = 5;
    let sec = if rest.get(pos) == Some(&b':') {
        if rest.len() < pos + 3 {
            return None;
        }
        let s = parse_digits(&rest[pos + 1..pos + 3])?;
        if s > 59 {
            return None;
        }
        pos += 3;
        s
    } else {
        0
    };
    let mut ms: i64 = 0;
    if rest.get(pos) == Some(&b'.') {
        pos += 1;
        let start = pos;
        while pos < rest.len() && rest[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == start {
            return None;
        }
        // JS Date.parse takes the first 3 fractional digits (zero-padded right) as milliseconds
        let frac = &rest[start..pos];
        let d0 = i64::from(frac[0] - b'0');
        let d1 = i64::from(frac.get(1).map_or(0, |c| c - b'0'));
        let d2 = i64::from(frac.get(2).map_or(0, |c| c - b'0'));
        ms = d0 * 100 + d1 * 10 + d2;
    }
    if hour == 24 && (min != 0 || sec != 0 || ms != 0) {
        return None;
    }
    let tz = &rest[pos..];
    let offset_ms: i64 = match tz {
        b"Z" | b"z" | b"" => 0,
        _ => {
            let sign: i64 = match *tz.first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let t = &tz[1..];
            let (oh, om) = if t.len() == 5 && t[2] == b':' {
                (parse_digits(&t[0..2])?, parse_digits(&t[3..5])?)
            } else if t.len() == 4 {
                (parse_digits(&t[0..2])?, parse_digits(&t[2..4])?)
            } else {
                return None;
            };
            if oh > 23 || om > 59 {
                return None;
            }
            sign * (i64::from(oh) * 60 + i64::from(om)) * 60_000
        }
    };
    let total_ms = days * 86_400_000
        + i64::from(hour) * 3_600_000
        + i64::from(min) * 60_000
        + i64::from(sec) * 1_000
        + ms
        - offset_ms;
    Some(total_ms as f64)
}

/// Format UTC epoch milliseconds as `YYYY-MM-DD HH:MM`, matching
/// `new Date(now).toISOString().replace('T', ' ').slice(0, 16)`.
pub fn format_utc_minute(ms: f64) -> String {
    let total_secs = (ms / 1000.0).floor() as i64;
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}
