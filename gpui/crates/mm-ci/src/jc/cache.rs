//! Local cache layout, channel resolution, message formatting and `--since` parsing for `mm-ci jc`.
//!
//! Keeps the exact on-disk cache format of `tools/jean-claude/jc.mjs` (`channels.json`,
//! `state.json`, `cache/<channelId>.jsonl`, `watch-<channelId>.json`).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::js::{format_iso_utc, parse_iso_utc_ms, slice_utf16};

pub struct Paths {
    pub home: PathBuf,
    pub cache: PathBuf,
    pub downloads: PathBuf,
    pub state: PathBuf,
    pub channels: PathBuf,
}

impl Paths {
    pub fn from_home(home: PathBuf) -> Self {
        let cache = home.join("cache");
        let downloads = home.join("downloads");
        let state = home.join("state.json");
        let channels = home.join("channels.json");
        Self {
            home,
            cache,
            downloads,
            state,
            channels,
        }
    }

    pub fn default_home() -> PathBuf {
        if let Ok(h) = std::env::var("JC_HOME") {
            if !h.is_empty() {
                return PathBuf::from(h);
            }
        }
        let base = std::env::var("LOCALAPPDATA")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var("HOME")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| ".".into());
                PathBuf::from(home).join(".local")
            });
        base.join("JeanClaude")
    }
}

pub fn read_json_or(path: &Path, default: Value) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(default)
}

pub fn write_json(path: &Path, val: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let text = mm_core::js::stringify(val, "  ");
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_channels(paths: &Paths) -> Option<Vec<Value>> {
    fs::read_to_string(&paths.channels)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().cloned())
}

pub fn channel_label(c: &Value) -> String {
    let name = c.get("name").and_then(Value::as_str).unwrap_or("");
    let ctype = c.get("type").and_then(Value::as_i64).unwrap_or(0);
    let parent = c.get("parent").and_then(Value::as_str).filter(|s| !s.is_empty());
    if let Some(p) = parent {
        if (10..=12).contains(&ctype) {
            return format!("{p} > {name}");
        }
    }
    format!("#{name}")
}

pub fn resolve_channel(paths: &Paths, chan_ref: &str) -> Result<Value, String> {
    let list = read_channels(paths).ok_or_else(|| "Run `servers` first.".to_string())?;
    if let Some(exact) = list
        .iter()
        .find(|c| c.get("id").and_then(Value::as_str) == Some(chan_ref))
    {
        return Ok(exact.clone());
    }
    let target = chan_ref.strip_prefix('#').unwrap_or(chan_ref).to_lowercase();
    let hits: Vec<&Value> = list
        .iter()
        .filter(|c| {
            c.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n.to_lowercase() == target)
        })
        .collect();
    match hits.len() {
        1 => Ok(hits[0].clone()),
        0 => Err(format!("No channel \"{chan_ref}\". See `servers`.")),
        _ => {
            let desc: Vec<String> = hits
                .iter()
                .map(|c| {
                    let id = c.get("id").and_then(Value::as_str).unwrap_or("");
                    let ctx = c
                        .get("parent")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .or_else(|| c.get("guildName").and_then(Value::as_str))
                        .unwrap_or("");
                    format!("{id} ({ctx})")
                })
                .collect();
            Err(format!("\"{chan_ref}\" is ambiguous: {}", desc.join(", ")))
        }
    }
}

pub fn parse_since(spec: Option<&str>, now_ms: i64) -> Result<i64, String> {
    let Some(spec) = spec.filter(|s| !s.is_empty()) else {
        return Ok(0);
    };
    if let Some(unit) = spec.chars().last() {
        let num_part = &spec[..spec.len() - unit.len_utf8()];
        if !num_part.is_empty() && num_part.bytes().all(|b| b.is_ascii_digit()) {
            let mul: Option<i64> = match unit {
                'h' => Some(3_600_000),
                'd' => Some(86_400_000),
                'w' => Some(604_800_000),
                _ => None,
            };
            if let Some(m) = mul {
                let n: i64 = num_part
                    .parse()
                    .map_err(|_| format!("Bad --since: {spec} (use 12h, 3d, 2w or a date)"))?;
                return Ok(now_ms - n * m);
            }
        }
    }
    parse_iso_utc_ms(spec).ok_or_else(|| format!("Bad --since: {spec} (use 12h, 3d, 2w or a date)"))
}

/// Slim a Discord API message object to the cached `.jsonl` line schema.
pub fn slim_message(m: &Value, ch_id: &str) -> Value {
    let ts_raw = m.get("timestamp").and_then(Value::as_str).unwrap_or("");
    let ts = parse_iso_utc_ms(ts_raw)
        .map(format_iso_utc)
        .unwrap_or_else(|| ts_raw.to_string());
    let author_obj = m.get("author");
    let global_name = author_obj
        .and_then(|a| a.get("global_name"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let username = author_obj.and_then(|a| a.get("username")).and_then(Value::as_str);
    let author_name = global_name.or(username);
    let uid = author_obj.and_then(|a| a.get("id")).cloned();
    let bot = author_obj.and_then(|a| a.get("bot")).is_some_and(mm_core::js::truthy);

    let att: Vec<Value> = m
        .get("attachments")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|a| {
            let mut obj = Map::new();
            if let Some(v) = a.get("filename") {
                obj.insert("name".into(), v.clone());
            }
            if let Some(v) = a.get("size") {
                obj.insert("size".into(), v.clone());
            }
            if let Some(v) = a.get("content_type") {
                obj.insert("type".into(), v.clone());
            }
            Value::Object(obj)
        })
        .collect();

    let emb: Vec<Value> = m
        .get("embeds")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .filter_map(|e| {
            let parts: Vec<&str> = [
                e.get("title").and_then(Value::as_str),
                e.get("description").and_then(Value::as_str),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
            if parts.is_empty() {
                None
            } else {
                Some(Value::String(parts.join(" - ")))
            }
        })
        .collect();

    let reply = m
        .pointer("/message_reference/message_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|s| Value::String(s.to_string()))
        .unwrap_or(Value::Null);

    let react: Vec<Value> = m
        .get("reactions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|r| {
            let ename = r.pointer("/emoji/name").and_then(Value::as_str).unwrap_or("undefined");
            let count = r.get("count").map(mm_core::js::string).unwrap_or_default();
            Value::String(format!("{ename}x{count}"))
        })
        .collect();

    let mut out = Map::new();
    if let Some(id) = m.get("id") {
        out.insert("id".into(), id.clone());
    }
    out.insert("ts".into(), Value::String(ts));
    out.insert("ch".into(), Value::String(ch_id.to_string()));
    if let Some(a) = author_name {
        out.insert("author".into(), Value::String(a.to_string()));
    }
    if let Some(u) = username {
        out.insert("user".into(), Value::String(u.to_string()));
    }
    if let Some(u) = uid {
        out.insert("uid".into(), u);
    }
    out.insert("bot".into(), Value::Bool(bot));
    if let Some(c) = m.get("content") {
        out.insert("content".into(), c.clone());
    }
    out.insert("att".into(), Value::Array(att));
    out.insert("emb".into(), Value::Array(emb));
    out.insert("reply".into(), reply);
    out.insert("react".into(), Value::Array(react));
    Value::Object(out)
}

pub fn load_msgs(paths: &Paths, ch_id: &str) -> Result<Vec<Value>, String> {
    let f = paths.cache.join(format!("{ch_id}.jsonl"));
    if !f.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
    let mut out = Vec::new();
    for line in raw.split('\n') {
        if line.is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(line).map_err(|e| format!("{}: {e}", f.display()))?;
        out.push(v);
    }
    Ok(out)
}

pub fn fmt_msg(m: &Value, names: Option<&str>) -> String {
    let ts = m.get("ts").and_then(Value::as_str).unwrap_or("");
    let t = slice_utf16(ts, 16).replace('T', " ");
    let mut extras: Vec<String> = Vec::new();
    if let Some(r) = m.get("reply").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        extras.push(format!("↩{r}"));
    }
    let att = m.get("att").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    if !att.is_empty() {
        let items: Vec<String> = att
            .iter()
            .map(|a| {
                let name = a.get("name").and_then(Value::as_str).unwrap_or("");
                let size = a.get("size").and_then(Value::as_f64).unwrap_or(0.0);
                let kb = mm_core::js::round(size / 1024.0) as i64;
                format!("{name} {kb}KB")
            })
            .collect();
        extras.push(format!("[files: {}]", items.join(", ")));
    }
    let emb = m.get("emb").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    if !emb.is_empty() {
        let joined = emb.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" | ");
        extras.push(format!("[embed: {}]", slice_utf16(&joined, 200)));
    }
    let react = m
        .get("react")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if !react.is_empty() {
        let joined = react.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
        extras.push(format!("({joined})"));
    }

    let author = m.get("author").and_then(Value::as_str).unwrap_or("undefined");
    let bot = if m.get("bot").is_some_and(mm_core::js::truthy) {
        " [bot]"
    } else {
        ""
    };
    let id = m.get("id").and_then(Value::as_str).unwrap_or("");
    let names_part = match names.filter(|s| !s.is_empty()) {
        Some(n) => format!(" {n}"),
        None => String::new(),
    };
    let content = m.get("content").and_then(Value::as_str).unwrap_or("");
    let extra_str = extras.join(" ");
    let extra_part = if extra_str.is_empty() {
        String::new()
    } else {
        format!(" {extra_str}")
    };
    format!("{t} {author}{bot} ({id}){names_part}: {content}{extra_part}")
}

/// Safe filename for a downloaded attachment: `<index>-<sanitized basename>`.
pub fn safe_attachment_name(index_1based: usize, filename: &str) -> String {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let mut sanitized = String::with_capacity(base.len());
    let mut in_bad = false;
    for ch in base.chars() {
        if mm_core::js::is_word(ch) || matches!(ch, '.' | '-') {
            sanitized.push(ch);
            in_bad = false;
        } else if !in_bad {
            sanitized.push('_');
            in_bad = true;
        }
    }
    format!("{index_1based}-{sanitized}")
}

pub fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.chars() {
        if mm_core::js::is_space(ch) {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

pub fn msg_ts_ms(m: &Value) -> i64 {
    m.get("ts")
        .and_then(Value::as_str)
        .and_then(parse_iso_utc_ms)
        .unwrap_or(0)
}
