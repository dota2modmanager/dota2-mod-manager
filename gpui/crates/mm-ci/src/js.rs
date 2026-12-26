//! Small JavaScript-compatible string, URI and UTC timestamp helpers shared across `mm-ci`.

/// Percent-encoding matching JS `encodeURIComponent`.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Prefix of `s` of at most `max_units` UTF-16 code units, matching JS `String.prototype.slice(0, n)`
/// without splitting a surrogate pair across a UTF-8 char boundary.
pub fn slice_utf16(s: &str, max_units: usize) -> &str {
    let mut units = 0;
    for (idx, ch) in s.char_indices() {
        let need = ch.len_utf16();
        if units + need > max_units {
            return &s[..idx];
        }
        units += need;
    }
    s
}

/// UTC `(year, month, day)` from days since 1970-01-01 (Howard Hinnant's algorithm).
pub fn days_to_ymd(z: i64) -> (i64, u32, u32) {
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

/// Howard Hinnant's days-from-civil algorithm: `(year, month, day)` UTC -> days since 1970-01-01.
pub fn ymd_to_days(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Format days since 1970-01-01 as `YYYY-MM-DD`.
pub fn format_days_iso(days: i64) -> String {
    let (y, m, d) = days_to_ymd(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Parse `YYYY-MM-DD` into days since 1970-01-01.
pub fn parse_iso_date(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(ymd_to_days(y, m, d))
}

/// UTC day of week (`0` = Sunday .. `6` = Saturday), matching `Date.prototype.getUTCDay()`.
pub fn weekday_utc(days: i64) -> usize {
    (days + 4).rem_euclid(7) as usize
}

/// Format UTC epoch milliseconds as `YYYY-MM-DD`.
pub fn day_of_ms(ms: i64) -> String {
    format_days_iso(ms.div_euclid(86_400_000))
}

/// Add `n` days to a `YYYY-MM-DD` string.
pub fn add_days_iso(day: &str, n: i64) -> Option<String> {
    parse_iso_date(day).map(|d| format_days_iso(d + n))
}

/// Current UTC time in milliseconds since the Unix epoch.
pub fn now_utc_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Parse an ISO-8601 date or timestamp into UTC epoch milliseconds (matching `Date.parse` for
/// `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM[:SS[.fff...]][Z|±HH:MM]`).
pub fn parse_iso_utc_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() == 10 {
        return parse_iso_date(s).map(|d| d * 86_400_000);
    }
    let (date_part, rest) = s.split_once('T').or_else(|| s.split_once('t'))?;
    let days = parse_iso_date(date_part)?;
    // split timezone suffix: Z / z / +HH:MM / -HH:MM / +HHMM / -HHMM
    let (time_part, tz_offset_ms) = if let Some(t) = rest.strip_suffix('Z').or_else(|| rest.strip_suffix('z')) {
        (t, 0i64)
    } else if let Some(pos) = rest.rfind(['+', '-']) {
        let (t, tz) = rest.split_at(pos);
        let sign = if tz.starts_with('-') { -1i64 } else { 1i64 };
        let tz_digits = &tz[1..];
        let (th, tm) = if let Some((h, m)) = tz_digits.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if tz_digits.len() == 4 {
            (tz_digits[..2].parse::<i64>().ok()?, tz_digits[2..].parse::<i64>().ok()?)
        } else {
            return None;
        };
        (t, sign * (th * 3600 + tm * 60) * 1000)
    } else {
        (rest, 0i64)
    };
    let (hms, frac_ms) = if let Some((a, b)) = time_part.split_once('.') {
        let mut ms_str = b.chars().take(3).collect::<String>();
        while ms_str.len() < 3 {
            ms_str.push('0');
        }
        (a, ms_str.parse::<i64>().ok()?)
    } else {
        (time_part, 0i64)
    };
    let mut parts = hms.split(':');
    let hh: i64 = parts.next()?.parse().ok()?;
    let mm: i64 = parts.next()?.parse().ok()?;
    let ss: i64 = match parts.next() {
        Some(v) => v.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() || !(0..=24).contains(&hh) || !(0..60).contains(&mm) || !(0..60).contains(&ss) {
        return None;
    }
    let local_ms = days * 86_400_000 + (hh * 3600 + mm * 60 + ss) * 1000 + frac_ms;
    Some(local_ms - tz_offset_ms)
}

/// Natural numeric-aware comparison matching `a.localeCompare(b, undefined, { numeric: true })`
/// on ASCII version strings and identifiers.
pub fn locale_compare_numeric(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek(), ib.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(&ca), Some(&cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(&c) = ia.peek() {
                    if c.is_ascii_digit() {
                        na.push(c);
                        ia.next();
                    } else {
                        break;
                    }
                }
                let mut nb = String::new();
                while let Some(&c) = ib.peek() {
                    if c.is_ascii_digit() {
                        nb.push(c);
                        ib.next();
                    } else {
                        break;
                    }
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let cmp = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if cmp != Ordering::Equal {
                    return cmp;
                }
                let len_cmp = na.len().cmp(&nb.len());
                if len_cmp != Ordering::Equal {
                    return len_cmp;
                }
            }
            (Some(_), Some(_)) => {
                let mut sa = String::new();
                while let Some(&c) = ia.peek() {
                    if c.is_ascii_digit() {
                        break;
                    }
                    sa.push(c);
                    ia.next();
                }
                let mut sb = String::new();
                while let Some(&c) = ib.peek() {
                    if c.is_ascii_digit() {
                        break;
                    }
                    sb.push(c);
                    ib.next();
                }
                let cmp = mm_core::js::locale_compare(&sa, &sb);
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
        }
    }
}

fn split_utc_ms(ms: i64) -> (i64, u32, u32, u32, u32, u32, u32) {
    let total_secs = ms.div_euclid(1000);
    let sub_ms = ms.rem_euclid(1000) as u32;
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400) as u32;
    let (y, mo, d) = days_to_ymd(days);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    (y, mo, d, hh, mm, ss, sub_ms)
}

/// Format UTC epoch milliseconds as `YYYY-MM-DDTHH:MM:SS.fffZ`, matching `new Date(ms).toISOString()`.
pub fn format_iso_utc(ms: i64) -> String {
    let (y, mo, d, hh, mm, ss, sub_ms) = split_utc_ms(ms);
    format!("{y:04}-{mo:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{sub_ms:03}Z")
}

/// Format UTC epoch milliseconds as `YYYYMMDDTHHMMSSZ`, matching SigV4 `x-amz-date`.
pub fn format_amz_stamp(ms: i64) -> String {
    let (y, mo, d, hh, mm, ss, _) = split_utc_ms(ms);
    format!("{y:04}{mo:02}{d:02}T{hh:02}{mm:02}{ss:02}Z")
}

/// Match JS `Math.round`: halves round toward +Infinity.
pub fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// UTF-16 code unit count, matching JS `String.prototype.length`.
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// UTC hour (0..=23) of epoch milliseconds, matching `new Date(ms).getUTCHours()`.
pub fn utc_hour(ms: i64) -> u32 {
    split_utc_ms(ms).3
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

fn month_abbr(s: &str) -> Option<u32> {
    if s.len() < 3 {
        return None;
    }
    match s[..3].to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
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

fn parse_hms(s: &str) -> Option<(u32, u32, u32)> {
    let mut parts = s.split(':');
    let h: u32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let sec: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || h > 23 || m > 59 || sec > 59 {
        return None;
    }
    Some((h, m, sec))
}

fn parse_tz_offset_ms(s: &str) -> Option<i64> {
    if s.eq_ignore_ascii_case("GMT") || s.eq_ignore_ascii_case("UTC") || s == "Z" || s == "z" {
        return Some(0);
    }
    let b = s.as_bytes();
    let sign: i64 = match *b.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let rest = &s[1..];
    let (h, m) = if rest.len() == 4 {
        (
            rest[..2].parse::<u32>().ok()?,
            rest[2..4].parse::<u32>().ok()?,
        )
    } else if rest.len() == 5 && rest.as_bytes()[2] == b':' {
        (
            rest[..2].parse::<u32>().ok()?,
            rest[3..5].parse::<u32>().ok()?,
        )
    } else {
        return None;
    };
    if h > 23 || m > 59 {
        return None;
    }
    Some(sign * (i64::from(h) * 60 + i64::from(m)) * 60_000)
}

/// Parse an HTTP-date (RFC 9110 IMF-fixdate, RFC 850, asctime) or ISO-8601 timestamp into UTC
/// epoch milliseconds, matching JS `Date.parse` for `Last-Modified` headers.
pub fn parse_http_date_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let iso = crate::radar::time::parse_date_ms(s);
    if iso.is_finite() {
        return Some(iso as i64);
    }
    let without_day = if let Some((_, after)) = s.split_once(',') {
        after.trim()
    } else {
        s
    };
    let tokens: Vec<&str> = without_day.split_whitespace().collect();

    // IMF-fixdate / RFC 2822: `26 Dec 2026 05:00:28 GMT`
    if tokens.len() == 5 {
        if let (Ok(day), Some(month), Ok(year), Some((hh, mm, ss)), Some(tz)) = (
            tokens[0].parse::<u32>(),
            month_abbr(tokens[1]),
            tokens[2].parse::<i64>(),
            parse_hms(tokens[3]),
            parse_tz_offset_ms(tokens[4]),
        ) {
            if day >= 1 && day <= days_in_month(year, month) {
                let days = days_from_civil(year, month, day);
                return Some(
                    days * 86_400_000
                        + i64::from(hh) * 3_600_000
                        + i64::from(mm) * 60_000
                        + i64::from(ss) * 1_000
                        - tz,
                );
            }
        }
        // asctime: `Sat Dec 26 05:00:28 2026`
        if !s.contains(',') {
            if let (Some(month), Ok(day), Some((hh, mm, ss)), Ok(year)) = (
                month_abbr(tokens[1]),
                tokens[2].parse::<u32>(),
                parse_hms(tokens[3]),
                tokens[4].parse::<i64>(),
            ) {
                if day >= 1 && day <= days_in_month(year, month) {
                    let days = days_from_civil(year, month, day);
                    return Some(
                        days * 86_400_000
                            + i64::from(hh) * 3_600_000
                            + i64::from(mm) * 60_000
                            + i64::from(ss) * 1_000,
                    );
                }
            }
        }
        return None;
    }

    // RFC 850: `26-Dec-26 05:00:28 GMT`
    if tokens.len() == 3 {
        let mut dmy = tokens[0].split('-');
        let day: u32 = dmy.next()?.parse().ok()?;
        let month = month_abbr(dmy.next()?)?;
        let y_raw: i64 = dmy.next()?.parse().ok()?;
        if dmy.next().is_some() {
            return None;
        }
        let year = if y_raw < 100 {
            if y_raw >= 50 {
                1900 + y_raw
            } else {
                2000 + y_raw
            }
        } else {
            y_raw
        };
        let (hh, mm, ss) = parse_hms(tokens[1])?;
        let tz = parse_tz_offset_ms(tokens[2])?;
        if day < 1 || day > days_in_month(year, month) {
            return None;
        }
        let days = days_from_civil(year, month, day);
        return Some(
            days * 86_400_000
                + i64::from(hh) * 3_600_000
                + i64::from(mm) * 60_000
                + i64::from(ss) * 1_000
                - tz,
        );
    }

    None
}
