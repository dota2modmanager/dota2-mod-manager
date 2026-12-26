//! Number, date, string and URL formatting matching Node 24's JavaScript semantics.

use serde_json::Value;

/// ECMA-262 `Math.round`: halves go toward +infinity (unlike `f64::round` which goes away from 0).
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 {
        let r = f + 1.0;
        // Preserve JS Math.round(-0.1) === -0
        if r == 0.0 && x.is_sign_negative() {
            -0.0
        } else {
            r
        }
    } else {
        f
    }
}

/// Convert an `f64` into a JSON value matching JS `JSON.stringify`: exact safe integers serialize
/// without `.0`, `-0.0` becomes `0`, and non-finite values become `null`.
pub fn js_num(v: f64) -> Value {
    if !v.is_finite() {
        return Value::Null;
    }
    let v = if v == 0.0 { 0.0 } else { v };
    if v.fract() == 0.0 && v.abs() <= 9_007_199_254_740_992.0 {
        return Value::from(v as i64);
    }
    serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number)
}

pub fn is_js_integer(n: f64) -> bool {
    n.is_finite() && n.fract() == 0.0
}

/// ECMA-262 `Number.prototype.toFixed(0)`: exact binary-float rounding with half away from zero.
pub fn to_fixed_0(x: f64) -> String {
    if !x.is_finite() {
        return if x.is_nan() {
            "NaN".into()
        } else if x.is_sign_negative() {
            "-Infinity".into()
        } else {
            "Infinity".into()
        };
    }
    if x == 0.0 {
        return "0".into();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let abs = x.abs();
    // An IEEE-754 f64 is an exact midpoint for 0 fractional digits iff its fractional part is 0.5.
    if abs.fract() == 0.5 {
        format!("{sign}{:.0}", abs.floor() + 1.0)
    } else {
        format!("{sign}{abs:.0}")
    }
}

/// ECMA-262 `Number.prototype.toFixed(1)`: exact binary-float rounding with half away from zero.
pub fn to_fixed_1(x: f64) -> String {
    if !x.is_finite() {
        return if x.is_nan() {
            "NaN".into()
        } else if x.is_sign_negative() {
            "-Infinity".into()
        } else {
            "Infinity".into()
        };
    }
    if x == 0.0 {
        return "0.0".into();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let abs = x.abs();
    // For 1 decimal place, exact midpoint (2n+1)/20 has denominator 4*5; binary floats have no
    // factor of 5 in their denominator, so exact ties occur only at .25 and .75.
    let frac = abs.fract();
    if frac == 0.25 {
        format!("{sign}{:.0}.3", abs.floor())
    } else if frac == 0.75 {
        format!("{sign}{:.0}.8", abs.floor())
    } else {
        format!("{sign}{abs:.1}")
    }
}

/// Matching `new Intl.NumberFormat('en-US').format(Math.round(n))`.
pub fn fmt_num(n: f64) -> String {
    if !n.is_finite() {
        return if n.is_nan() {
            "NaN".into()
        } else if n.is_sign_negative() {
            "-∞".into()
        } else {
            "∞".into()
        };
    }
    let r = js_round(n);
    if r == 0.0 {
        return if r.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    let neg = r < 0.0;
    let abs = r.abs();
    let digits = format!("{abs:.0}");
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + usize::from(neg));
    if neg {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        let left = digits.len() - i;
        if i > 0 && left.is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn pct(v: Option<f64>) -> String {
    match v {
        None => "n/a".into(),
        Some(x) => format!("{}%", to_fixed_1(x)),
    }
}

pub fn safe(s: &str) -> String {
    s.replace('|', "/")
}

/// "1,240 (+180)" - the number, and what it did since last week.
pub fn delta(now: f64, before: Option<f64>) -> String {
    let Some(before) = before else {
        return fmt_num(now);
    };
    let d = now - before;
    if d.abs() < 0.005 {
        return format!("{} (=)", fmt_num(now));
    }
    let sign = if d > 0.0 { "+" } else { "" };
    let rounded = if is_js_integer(now) && is_js_integer(before) {
        fmt_num(d)
    } else {
        to_fixed_1(d)
    };
    format!("{} ({sign}{rounded})", fmt_num(now))
}

/// A position to one decimal, and how far it moved. Lower is better, so a minus is good news.
pub fn delta_pos(now: f64, before: Option<f64>) -> String {
    let shown = to_fixed_1(now);
    let Some(before) = before else { return shown };
    let d = now - before;
    if d.abs() < 0.05 {
        return format!("{shown} (=)");
    }
    let sign = if d > 0.0 { "+" } else { "" };
    format!("{shown} ({sign}{})", to_fixed_1(d))
}

/// "1 page", "3 pages".
pub fn plural(n: f64, word: &str) -> String {
    format!("{} {word}{}", fmt_num(n), if n == 1.0 { "" } else { "s" })
}

/// Just the movement, for a column that sits next to the number itself.
pub fn movement(now: f64, before: Option<f64>) -> String {
    let Some(before) = before else {
        return "first week".into();
    };
    let d = now - before;
    if d.abs() < 0.005 {
        return "no change".into();
    }
    let sign = if d > 0.0 { "+" } else { "" };
    if is_js_integer(now) && is_js_integer(before) {
        format!("{sign}{}", fmt_num(d))
    } else {
        format!("{sign}{}", to_fixed_1(d))
    }
}

/// Prefix slice bounded by UTF-16 code units, matching JS `str.slice(0, max_units)` without ever
/// splitting a UTF-8 character.
pub fn js_slice_prefix(s: &str, max_units: usize) -> &str {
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

/// Matching ECMA-262 `encodeURIComponent`: leaves `A-Za-z0-9-_.!~*'()` unescaped, encodes
/// everything else as uppercase `%XX`.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Howard Hinnant's civil-from-days algorithm: days since 1970-01-01 -> (year, month, day) UTC.
pub fn days_to_ymd(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    (y, m as u32, d as u32)
}

/// Howard Hinnant's days-from-civil algorithm: (year, month, day) UTC -> days since 1970-01-01.
pub fn ymd_to_days(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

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

/// `YYYY-MM-DD`, `n` days before `now_ms` (Unix epoch milliseconds), in UTC.
pub fn day_ago_from(now_ms: i64, n: i64) -> String {
    let ms = now_ms - n * 86_400_000;
    format_days_iso(ms.div_euclid(86_400_000))
}

/// Bing dates arrive as `/Date(1723680000000)/` (sometimes with a timezone offset suffix).
pub fn as_bing_date(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(Value::as_str)?;
    let start = s.find("/Date(")? + "/Date(".len();
    let digits: String = s[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    let ms: i64 = digits.parse().ok()?;
    Some(format_days_iso(ms.div_euclid(86_400_000)))
}

/// Adds up from a plain zero. `Iterator::sum` starts floats at -0.0, so a week in which nothing
/// came back was printed as "-0".
pub fn total_of(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(0.0, add)
}

pub fn add(a: f64, b: f64) -> f64 {
    a + b
}

pub fn num_val(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}
