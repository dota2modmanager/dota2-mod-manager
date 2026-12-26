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
fn civil_from_days(z: i64) -> (i64, u32, u32) {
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

fn split_utc_ms(ms: i64) -> (i64, u32, u32, u32, u32, u32, u32) {
    let total_secs = ms.div_euclid(1000);
    let sub_ms = ms.rem_euclid(1000) as u32;
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400) as u32;
    let (y, mo, d) = civil_from_days(days);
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
