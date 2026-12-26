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
