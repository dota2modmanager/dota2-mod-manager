//! Dota 2 update tracking from SteamTracking/GameTracking-Dota2:
//! `dota-diff` compares two builds, `dota-watch` posts each new build to the "Dota updates" issue
//! (and pings Discord when the app's patch inputs change), and `patch-impact` maintains
//! `patch-impact.json` for the catalog.

pub mod diff;
pub mod diff_io;
pub mod http;
pub mod patch_impact;
pub mod watch;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_net;

/// Case-insensitive order, breaking ties by exact text: stands in for JS `localeCompare`.
pub(crate) fn cmp_ci(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

/// First non-empty value of `GH_TOKEN` or `GITHUB_TOKEN`.
pub(crate) fn github_token() -> String {
    env_non_empty("GH_TOKEN").or_else(|| env_non_empty("GITHUB_TOKEN")).unwrap_or_default()
}

pub(crate) fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// Thousands-separated integer, matching JS `Number(n).toLocaleString('en')`.
pub(crate) fn fmt_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        let left = s.len() - i;
        if i > 0 && left.is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub(crate) fn fmt_build(build: Option<u64>) -> String {
    build.map_or_else(|| "null".into(), |n| n.to_string())
}

pub(crate) fn fmt_schema_bytes(val: Option<&str>) -> String {
    let Some(v) = val else {
        return "none".into();
    };
    let size = v.split(':').nth(1).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    format!("{} bytes", fmt_commas(size))
}

pub(crate) fn day_of(date: &str) -> &str {
    date.get(..10).unwrap_or(date)
}

pub(crate) fn is_sha40(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
