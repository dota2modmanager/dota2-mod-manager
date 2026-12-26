//! Implementations of all `mm-ci jc` subcommands.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};
use serde_json::{json, Map, Value};

use super::api::{cmp_id, discover_channels, id_at, is_forum, is_textual, DiscordApi, PERMS};
use super::cache::{
    channel_label, collapse_ws, fmt_msg, load_msgs, msg_ts_ms, parse_since, read_channels, read_json_or,
    resolve_channel, safe_attachment_name, slim_message, write_json,
};
use super::typo;
use super::{Args, JcCtx};
use crate::bases::base64_of;
use crate::js::{encode_uri_component, slice_utf16};
use crate::Out;

pub fn cmd_whoami(ctx: &JcCtx, out: Out) -> Result<u8, String> {
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let me = api.get("/users/@me")?.ok_or_else(|| "empty /users/@me".to_string())?;
    let user = me.get("username").and_then(Value::as_str).unwrap_or("");
    let gname = me
        .get("global_name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("-");
    let id = me.get("id").and_then(Value::as_str).unwrap_or("");
    tell!(out, "{user} ({gname}) id={id}");
    Ok(0)
}

pub fn cmd_invite(ctx: &JcCtx, out: Out) -> Result<u8, String> {
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let me = api
        .get("/oauth2/applications/@me")?
        .ok_or_else(|| "empty /oauth2/applications/@me".to_string())?;
    let id = me.get("id").and_then(Value::as_str).unwrap_or("");
    tell!(
        out,
        "https://discord.com/oauth2/authorize?client_id={id}&scope=bot&permissions={PERMS}"
    );
    Ok(0)
}

pub fn cmd_servers(ctx: &JcCtx, out: Out) -> Result<u8, String> {
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let list = discover_channels(&api)?;
    write_json(&ctx.paths.channels, &Value::Array(list.clone()))?;
    let mut cur_guild: Option<&str> = None;
    for c in &list {
        let gid = c.get("guild").and_then(Value::as_str).unwrap_or("");
        if cur_guild != Some(gid) {
            cur_guild = Some(gid);
            let gname = c.get("guildName").and_then(Value::as_str).unwrap_or("");
            tell!(out, "\n== {gname} ({gid})");
        }
        let cid = c.get("id").and_then(Value::as_str).unwrap_or("");
        let ctype = c.get("type").and_then(Value::as_i64).unwrap_or(0);
        let tag = if is_forum(ctype) { "[forum] " } else { "" };
        tell!(out, "  {cid}  {tag}{}", channel_label(c));
    }
    Ok(0)
}

pub fn cmd_sync(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let all_chans = discover_channels(&api)?;
    write_json(&ctx.paths.channels, &Value::Array(all_chans.clone()))?;
    let list: Vec<Value> = all_chans
        .into_iter()
        .filter(|c| is_textual(c.get("type").and_then(Value::as_i64).unwrap_or(-1)))
        .collect();

    let mut st = read_json_or(&ctx.paths.state, json!({}))
        .as_object()
        .cloned()
        .unwrap_or_default();
    let days: f64 = args
        .flag_str("days")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(30.0);
    let floor = id_at((ctx.now_ms)() - (days * 86_400_000.0) as i64);

    let mut total = 0usize;
    let mut empty_text = 0usize;
    let mut seen = 0usize;

    for ch in &list {
        let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
        let mut after = st
            .get(ch_id)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| floor.clone());
        let mut fresh: Vec<Value> = Vec::new();
        loop {
            let route = format!("/channels/{ch_id}/messages?limit=100&after={after}");
            let Some(mut page) = api.get(&route)?.and_then(|v| v.as_array().cloned()) else {
                break;
            };
            if page.is_empty() {
                break;
            }
            page.sort_by(|a, b| {
                cmp_id(
                    a.get("id").and_then(Value::as_str).unwrap_or(""),
                    b.get("id").and_then(Value::as_str).unwrap_or(""),
                )
            });
            let page_len = page.len();
            if let Some(last_id) = page.last().and_then(|m| m.get("id")).and_then(Value::as_str) {
                after = last_id.to_string();
            }
            fresh.extend(page);
            if page_len < 100 {
                break;
            }
        }
        if fresh.is_empty() {
            continue;
        }
        let rows: Vec<Value> = fresh.iter().map(|m| slim_message(m, ch_id)).collect();
        for r in &rows {
            seen += 1;
            let no_content = r.get("content").and_then(Value::as_str).unwrap_or("").is_empty();
            let no_att = r.get("att").and_then(Value::as_array).is_none_or(Vec::is_empty);
            let no_emb = r.get("emb").and_then(Value::as_array).is_none_or(Vec::is_empty);
            if no_content && no_att && no_emb {
                empty_text += 1;
            }
        }
        let cache_file = ctx.paths.cache.join(format!("{ch_id}.jsonl"));
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&cache_file)
            .map_err(|e| format!("{}: {e}", cache_file.display()))?;
        for r in &rows {
            writeln!(f, "{}", mm_core::js::stringify(r, "")).map_err(|e| format!("{}: {e}", cache_file.display()))?;
        }
        st.insert(ch_id.to_string(), Value::String(after));
        total += rows.len();
        tell!(out, "{}: +{}", channel_label(ch), rows.len());
    }

    write_json(&ctx.paths.state, &Value::Object(st))?;
    tell!(out, "synced {total} new messages");
    if seen > 10 && (empty_text as f64 / seen as f64) > 0.5 {
        tell!(
            out,
            "WARNING: most messages came back empty - enable \"Message Content Intent\" in the Developer Portal (Bot tab)."
        );
    }
    Ok(0)
}

pub fn cmd_read(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let chan_ref = args.pos(1).ok_or_else(|| "read <#channel|id>".to_string())?;
    let ch = resolve_channel(&ctx.paths, chan_ref)?;
    let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
    let t0 = parse_since(args.flag_str("since"), (ctx.now_ms)())?;
    let last: usize = args.flag_str("last").and_then(|s| s.parse().ok()).unwrap_or(50);
    let mut msgs: Vec<Value> = load_msgs(&ctx.paths, ch_id)?
        .into_iter()
        .filter(|m| msg_ts_ms(m) >= t0)
        .collect();
    if msgs.len() > last {
        msgs = msgs.split_off(msgs.len() - last);
    }
    tell!(out, "-- {} ({})", channel_label(&ch), msgs.len());
    for m in &msgs {
        tell!(out, "{}", fmt_msg(m, None));
    }
    Ok(0)
}

pub fn cmd_dump(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let t0 = parse_since(Some(args.flag_str("since").unwrap_or("7d")), (ctx.now_ms)())?;
    let max: usize = args.flag_str("max").and_then(|s| s.parse().ok()).unwrap_or(400);
    let list = read_channels(&ctx.paths).ok_or_else(|| "Run `sync` first.".to_string())?;
    for ch in &list {
        let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
        let msgs: Vec<Value> = load_msgs(&ctx.paths, ch_id)?
            .into_iter()
            .filter(|m| msg_ts_ms(m) >= t0)
            .collect();
        if msgs.is_empty() {
            continue;
        }
        let gname = ch.get("guildName").and_then(Value::as_str).unwrap_or("");
        tell!(out, "\n-- {} [{gname}] {} msgs", channel_label(ch), msgs.len());
        let start = msgs.len().saturating_sub(max);
        for m in &msgs[start..] {
            let line = fmt_msg(m, None);
            tell!(out, "{}", slice_utf16(&line, 600));
        }
    }
    Ok(0)
}

pub fn cmd_search(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let pat = args.pos(1).ok_or_else(|| "search <regex>".to_string())?;
    let re = RegexBuilder::new(pat)
        .case_insensitive(true)
        .build()
        .map_err(|e| format!("bad regex: {e}"))?;
    let t0 = parse_since(args.flag_str("since"), (ctx.now_ms)())?;
    let list = read_channels(&ctx.paths).ok_or_else(|| "Run `sync` first.".to_string())?;
    for ch in &list {
        let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
        let lbl = channel_label(ch);
        for m in load_msgs(&ctx.paths, ch_id)? {
            if msg_ts_ms(&m) < t0 {
                continue;
            }
            let content = m.get("content").and_then(Value::as_str).unwrap_or("");
            let att_hit = m.get("att").and_then(Value::as_array).is_some_and(|arr| {
                arr.iter()
                    .any(|a| a.get("name").and_then(Value::as_str).is_some_and(|n| re.is_match(n)))
            });
            if re.is_match(content) || att_hit {
                tell!(out, "{}", fmt_msg(&m, Some(&lbl)));
            }
        }
    }
    Ok(0)
}

fn is_pasted_voice(t: &str) -> bool {
    static LIST_RE: OnceLock<Regex> = OnceLock::new();
    let list_re = LIST_RE.get_or_init(|| Regex::new(r"(?m)^\s*([-*]|\d+[.)])\s").unwrap());
    let u16_len = t.encode_utf16().count();
    u16_len > 220 || t.contains('\u{2014}') || t.split('\n').count() > 4 || (u16_len > 120 && list_re.is_match(t))
}

pub fn cmd_corpus(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let uid = args
        .pos(1)
        .ok_or_else(|| "corpus <userId> [--since 365d] [--out file]".to_string())?;
    let t0 = parse_since(Some(args.flag_str("since").unwrap_or("365d")), (ctx.now_ms)())?;
    let list = read_channels(&ctx.paths).ok_or_else(|| "Run `sync` first.".to_string())?;
    let mut all: HashMap<String, Value> = HashMap::new();
    for ch in &list {
        let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
        for m in load_msgs(&ctx.paths, ch_id)? {
            if let Some(id) = m.get("id").and_then(Value::as_str) {
                all.insert(id.to_string(), m);
            }
        }
    }
    let mut vals: Vec<&Value> = all.values().collect();
    vals.sort_by(|a, b| {
        cmp_id(
            a.get("id").and_then(Value::as_str).unwrap_or(""),
            b.get("id").and_then(Value::as_str).unwrap_or(""),
        )
    });
    let mut lines: Vec<String> = Vec::new();
    for m in vals {
        let content = m.get("content").and_then(Value::as_str).unwrap_or("");
        if m.get("uid").and_then(Value::as_str) != Some(uid)
            || content.trim().is_empty()
            || msg_ts_ms(m) < t0
            || is_pasted_voice(content)
        {
            continue;
        }
        let quoted = serde_json::to_string(content).unwrap_or_default();
        let reply_ctx = m
            .get("reply")
            .and_then(Value::as_str)
            .and_then(|rid| all.get(rid))
            .map(|r| {
                let ra = r.get("author").and_then(Value::as_str).unwrap_or("");
                let rc = r.get("content").and_then(Value::as_str).unwrap_or("");
                let rc_short = serde_json::to_string(slice_utf16(rc, 120)).unwrap_or_default();
                format!("   <- {ra}: {rc_short}")
            })
            .unwrap_or_default();
        lines.push(format!("{quoted}{reply_ctx}"));
    }
    if let Some(out_file) = args.flag_str("out") {
        let content = format!("{}\n", lines.join("\n"));
        fs::write(out_file, content).map_err(|e| format!("{out_file}: {e}"))?;
    } else {
        tell!(out, "{}", lines.join("\n"));
    }
    eprintln!("{} messages", lines.len());
    Ok(0)
}

pub fn download_message(ctx: &JcCtx, id: &str, ch_override: Option<&str>, out: Out) -> Result<(), String> {
    if !(15..=22).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("download: messageId is a number".into());
    }
    let ch_id = match ch_override {
        Some(c) => c.to_string(),
        None => {
            let mut found = None;
            for ch in read_channels(&ctx.paths).unwrap_or_default() {
                let cid = ch.get("id").and_then(Value::as_str).unwrap_or("");
                if load_msgs(&ctx.paths, cid)?
                    .iter()
                    .any(|m| m.get("id").and_then(Value::as_str) == Some(id))
                {
                    found = Some(cid.to_string());
                    break;
                }
            }
            found.ok_or_else(|| "Message not in cache; pass --channel <id>.".to_string())?
        }
    };
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let m = api.get(&format!("/channels/{ch_id}/messages/{id}"))?;
    let atts = m
        .as_ref()
        .and_then(|v| v.get("attachments"))
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| "No attachments.".to_string())?;
    let dir = ctx.paths.downloads.join(id);
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (i, a) in atts.iter().enumerate() {
        let size = a.get("size").and_then(Value::as_u64).unwrap_or(0);
        let filename = a.get("filename").and_then(Value::as_str).unwrap_or("file");
        if size > 50 * 1024 * 1024 {
            tell!(out, "skip {filename}: {size} bytes");
            continue;
        }
        let url = a.get("url").and_then(Value::as_str).unwrap_or("");
        let bytes = api.download_cdn(url)?;
        let dest = dir.join(safe_attachment_name(i + 1, filename));
        fs::write(&dest, bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
        tell!(out, "{}", dest.display());
    }
    Ok(())
}

pub fn cmd_download(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let id = args.pos(1).ok_or_else(|| "download <messageId>".to_string())?;
    download_message(ctx, id, args.flag_str("channel"), out)?;
    Ok(0)
}

pub fn cmd_download_all(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let t0 = parse_since(Some(args.flag_str("since").unwrap_or("7d")), (ctx.now_ms)())?;
    let list = read_channels(&ctx.paths).ok_or_else(|| "Run `sync` first.".to_string())?;
    let mut n = 0usize;
    for ch in &list {
        let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
        for m in load_msgs(&ctx.paths, ch_id)? {
            let mid = m.get("id").and_then(Value::as_str).unwrap_or("");
            let has_att = m.get("att").and_then(Value::as_array).is_some_and(|a| !a.is_empty());
            if msg_ts_ms(&m) < t0 || !has_att || ctx.paths.downloads.join(mid).exists() {
                continue;
            }
            let ts = m.get("ts").and_then(Value::as_str).unwrap_or("");
            tell!(out, "-- {} {ts} {mid}", channel_label(ch));
            download_message(ctx, mid, Some(ch_id), out)?;
            n += 1;
        }
    }
    tell!(
        out,
        "downloaded the attachments of {n} messages into {}",
        ctx.paths.downloads.display()
    );
    Ok(0)
}

pub fn send_text(
    ctx: &JcCtx,
    chan_ref: &str,
    text: &str,
    reply: Option<&str>,
    chat: bool,
    no_typo: bool,
    out: Out,
) -> Result<u8, String> {
    let ch = resolve_channel(&ctx.paths, chan_ref)?;
    let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
    if text.trim().is_empty() {
        return Err("Empty message.".into());
    }
    let u16_len = text.encode_utf16().count();
    if u16_len > 2000 {
        return Err(format!("Message is {u16_len} chars, Discord allows 2000."));
    }
    let parts: Vec<String> = if chat {
        text.split('\n')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(4)
            .map(str::to_string)
            .collect()
    } else {
        vec![text.to_string()]
    };
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let mut rnd = || (ctx.rng)();
    for (k, raw) in parts.iter().enumerate() {
        let content = if chat && !no_typo {
            typo::slip(raw, 0.01, &mut rnd)
        } else {
            raw.clone()
        };
        if chat {
            api.post(&format!("/channels/{ch_id}/typing"), None)?;
            let delay = (900 + content.encode_utf16().count() as u64 * 70).min(6000);
            (ctx.sleep_ms)(delay);
        }
        let mut body = Map::new();
        body.insert("content".into(), Value::String(content.clone()));
        body.insert("allowed_mentions".into(), json!({ "parse": [], "replied_user": false }));
        if k == 0 {
            if let Some(rep) = reply {
                body.insert(
                    "message_reference".into(),
                    json!({ "message_id": rep, "fail_if_not_exists": false }),
                );
            }
        }
        let m = api
            .post(&format!("/channels/{ch_id}/messages"), Some(&Value::Object(body)))?
            .ok_or_else(|| "empty response from send".to_string())?;
        let mid = m.get("id").and_then(Value::as_str).unwrap_or("");
        let slip_note = if content != *raw {
            format!(" (slip: {content})")
        } else {
            String::new()
        };
        tell!(out, "sent {mid} to {}{slip_note}", channel_label(&ch));
    }
    Ok(0)
}

pub fn cmd_send(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let chan_ref = args.pos(1).ok_or_else(|| "send <#channel|id> \"text\"".to_string())?;
    let text = match args.flag_str("file") {
        Some(f) => fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?,
        None => args.pos_from(2).join(" "),
    };
    send_text(
        ctx,
        chan_ref,
        &text,
        args.flag_str("reply"),
        args.has_flag("chat"),
        args.has_flag("no-typo"),
        out,
    )
}

pub struct WatchState {
    pub me: String,
    pub ch_id: String,
    pub guild_id: Option<String>,
    pub last: String,
    pub recent: Vec<(String, String)>,
    pub role_names: HashMap<String, String>,
    pub member_roles: HashMap<String, (i64, String)>,
}

fn author_display(m: &Value) -> &str {
    m.pointer("/author/global_name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| m.pointer("/author/username").and_then(Value::as_str))
        .unwrap_or("")
}

pub fn is_addressed_to_bot(m: &Value, me: &str) -> bool {
    static NAMED: OnceLock<Regex> = OnceLock::new();
    let named = NAMED.get_or_init(|| {
        RegexBuilder::new(r"(^|[^а-яёa-z])(жан[\s-]*клод|клод|jean[\s-]*claude|claude)")
            .case_insensitive(true)
            .build()
            .unwrap()
    });
    let uid = m.pointer("/author/id").and_then(Value::as_str).unwrap_or("");
    let is_bot = m.pointer("/author/bot").is_some_and(mm_core::js::truthy);
    if uid == me || is_bot {
        return false;
    }
    let content = m.get("content").and_then(Value::as_str).unwrap_or("");
    let mentioned = m
        .get("mentions")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.iter().any(|u| u.get("id").and_then(Value::as_str) == Some(me)));
    let tag_in_text = content.contains(&format!("<@{me}>"));
    let replied_to_me = m.pointer("/referenced_message/author/id").and_then(Value::as_str) == Some(me);
    mentioned || tag_in_text || replied_to_me || named.is_match(content)
}

/// One polling tick of `watch`: fetches messages after `state.last`, emits addressed lines, and
/// updates `watch-<ch>.json` when any message arrived.
pub fn watch_poll_once(
    api: &DiscordApi,
    state: &mut WatchState,
    state_file: &Path,
    now_ms: i64,
    out: Out,
) -> Result<(), String> {
    let mut batch = api
        .get(&format!(
            "/channels/{}/messages?after={}&limit=50",
            state.ch_id, state.last
        ))?
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    batch.sort_by(|a, b| {
        cmp_id(
            a.get("id").and_then(Value::as_str).unwrap_or(""),
            b.get("id").and_then(Value::as_str).unwrap_or(""),
        )
    });
    for m in &batch {
        if let Some(id) = m.get("id").and_then(Value::as_str) {
            state.last = id.to_string();
        }
        let uid = m.pointer("/author/id").and_then(Value::as_str).unwrap_or("");
        let mine = uid == state.me;
        let content = m.get("content").and_then(Value::as_str).unwrap_or("");
        let one_content = slice_utf16(&collapse_ws(content), 300).to_string();
        if is_addressed_to_bot(m, &state.me) {
            let roles_txt = roles_of(api, state, uid, now_ms)?;
            let att_len = m.get("attachments").and_then(Value::as_array).map_or(0, Vec::len);
            let att = if att_len > 0 {
                format!(" [+{att_len} файл]")
            } else {
                String::new()
            };
            let re_part = m
                .get("referenced_message")
                .filter(|v| v.is_object())
                .map(|rm| {
                    let rc = rm.get("content").and_then(Value::as_str).unwrap_or("");
                    let rc_one = slice_utf16(&collapse_ws(rc), 300).to_string();
                    format!(" | в ответ на {}: {rc_one}", author_display(rm))
                })
                .unwrap_or_default();
            let ctx_start = state.recent.len().saturating_sub(4);
            let ctx_str = state.recent[ctx_start..]
                .iter()
                .map(|(w, t)| format!("{w}: {t}"))
                .collect::<Vec<_>>()
                .join(" // ");
            let ctx_out = if ctx_str.is_empty() { "-" } else { &ctx_str };
            let mid = m.get("id").and_then(Value::as_str).unwrap_or("");
            tell!(
                out,
                ">> id={mid} {}{roles_txt}: {one_content}{att}{re_part} | до этого: {ctx_out}",
                author_display(m)
            );
        }
        let who = if mine { "Я" } else { author_display(m) };
        let short = slice_utf16(&one_content, 120).to_string();
        state.recent.push((who.to_string(), short));
        if state.recent.len() > 8 {
            state.recent.remove(0);
        }
    }
    if !batch.is_empty() {
        write_json(state_file, &json!({ "last": state.last }))?;
    }
    Ok(())
}

fn roles_of(api: &DiscordApi, state: &mut WatchState, uid: &str, now_ms: i64) -> Result<String, String> {
    let Some(ref gid) = state.guild_id else {
        return Ok(String::new());
    };
    if state.role_names.is_empty() {
        return Ok(String::new());
    }
    if let Some((at, txt)) = state.member_roles.get(uid) {
        if now_ms - *at < 600_000 {
            return Ok(txt.clone());
        }
    }
    let mem = api.get_quiet404(&format!("/guilds/{gid}/members/{uid}"))?;
    let names: Vec<&str> = mem
        .as_ref()
        .and_then(|v| v.get("roles"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .filter_map(|id| id.as_str().and_then(|s| state.role_names.get(s)).map(String::as_str))
        .collect();
    let txt = if names.is_empty() {
        String::new()
    } else {
        format!(" [{}]", names.join(", "))
    };
    state.member_roles.insert(uid.to_string(), (now_ms, txt.clone()));
    Ok(txt)
}

pub fn cmd_watch(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let chan_ref = args
        .pos(1)
        .ok_or_else(|| "watch <#channel|id> [--every 6]".to_string())?;
    let ch = resolve_channel(&ctx.paths, chan_ref)?;
    let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let guild_id = ch
        .get("guild")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let every_secs: f64 = args.flag_str("every").and_then(|s| s.parse().ok()).unwrap_or(6.0);
    let every_ms = (every_secs * 1000.0).max(0.0) as u64;

    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let me = api
        .get("/users/@me")?
        .and_then(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
        .ok_or_else(|| "empty /users/@me".to_string())?;
    let state_file = ctx.paths.home.join(format!("watch-{ch_id}.json"));

    let mut role_names = HashMap::new();
    if let Some(ref gid) = guild_id {
        if let Some(roles) = api
            .get(&format!("/guilds/{gid}/roles"))?
            .and_then(|v| v.as_array().cloned())
        {
            for r in roles {
                let rname = r.get("name").and_then(Value::as_str).unwrap_or("");
                let managed = r.get("managed").is_some_and(mm_core::js::truthy);
                if rname != "@everyone" && !managed {
                    if let Some(rid) = r.get("id").and_then(Value::as_str) {
                        role_names.insert(rid.to_string(), rname.to_string());
                    }
                }
            }
        }
    }

    let mut last = read_json_or(&state_file, json!({}))
        .get("last")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if last.is_none() {
        last = api.get(&format!("/channels/{ch_id}/messages?limit=1"))?.and_then(|v| {
            v.as_array()
                .and_then(|a| a.first())
                .and_then(|m| m.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string)
        });
    }
    let last = last.unwrap_or_else(|| id_at((ctx.now_ms)()));

    tell!(
        out,
        "watching {} as {me}, every {}s",
        channel_label(&ch),
        mm_core::js::number(every_ms as f64 / 1000.0)
    );
    let _ = out.flush();

    let mut state = WatchState {
        me,
        ch_id,
        guild_id,
        last,
        recent: Vec::new(),
        role_names,
        member_roles: HashMap::new(),
    };

    loop {
        if let Err(e) = watch_poll_once(&api, &mut state, &state_file, (ctx.now_ms)(), out) {
            tell!(out, "watch error: {e}");
        }
        let _ = out.flush();
        (ctx.sleep_ms)(every_ms);
    }
}

pub fn cmd_review(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let chan_ref = args
        .pos(1)
        .ok_or_else(|| "review <#channel|id> [--limit 300]".to_string())?;
    let ch = resolve_channel(&ctx.paths, chan_ref)?;
    let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
    let limit: usize = args.flag_str("limit").and_then(|s| s.parse().ok()).unwrap_or(300);

    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let me = api
        .get("/users/@me")?
        .and_then(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
        .ok_or_else(|| "empty /users/@me".to_string())?;

    let mut all: Vec<Value> = Vec::new();
    let mut before = String::new();
    while all.len() < limit {
        let b = api
            .get(&format!("/channels/{ch_id}/messages?limit=100{before}"))?
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        if b.is_empty() {
            break;
        }
        if let Some(last_id) = b.last().and_then(|m| m.get("id")).and_then(Value::as_str) {
            before = format!("&before={last_id}");
        }
        all.extend(b);
    }
    all.reverse();
    let first = all
        .iter()
        .position(|m| m.pointer("/author/id").and_then(Value::as_str) == Some(me.as_str()))
        .unwrap_or(0);
    let mut hit = 0usize;
    for m in &all[first..] {
        let r = m
            .get("reactions")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .map(|x| {
                let en = x.pointer("/emoji/name").and_then(Value::as_str).unwrap_or("");
                let cnt = x.get("count").map(mm_core::js::string).unwrap_or_default();
                format!("{en}{cnt}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        let mine = m.pointer("/author/id").and_then(Value::as_str) == Some(me.as_str());
        if mine && !r.is_empty() {
            hit += 1;
        }
        let re_tag = if !mine && m.pointer("/referenced_message/author/id").and_then(Value::as_str) == Some(me.as_str())
        {
            " (→JC)"
        } else {
            ""
        };
        let who = if mine { ">>JC" } else { author_display(m) };
        let content = m.get("content").and_then(Value::as_str).unwrap_or("");
        let clean = collapse_ws(content);
        let short = slice_utf16(&clean, 140);
        let react_part = if r.is_empty() {
            String::new()
        } else {
            format!("  [{r}]")
        };
        tell!(out, "{who}{re_tag}: {short}{react_part}");
    }
    tell!(out, "-- bot messages with reactions: {hit}");
    Ok(0)
}

pub fn cmd_react(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let chan_ref = args
        .pos(1)
        .ok_or_else(|| "react <#channel|id> <messageId> <emoji...>".to_string())?;
    let ch = resolve_channel(&ctx.paths, chan_ref)?;
    let ch_id = ch.get("id").and_then(Value::as_str).unwrap_or("");
    let id = args.pos(2).ok_or_else(|| "react: messageId?".to_string())?;
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    for e in args.pos_from(3) {
        let enc = encode_uri_component(e);
        api.put(&format!("/channels/{ch_id}/messages/{id}/reactions/{enc}/@me"))?;
        tell!(out, "reacted {e} on {id}");
    }
    Ok(0)
}

pub fn cmd_gif(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let gifs = read_json_or(&ctx.gifs_path, json!({}));
    let map = gifs.as_object().cloned().unwrap_or_default();
    if args.pos(1) == Some("list") {
        for (k, v) in &map {
            if k == "_" {
                continue;
            }
            let when = v.get("when").and_then(Value::as_str).unwrap_or("");
            tell!(out, "{k}: {when}");
        }
        return Ok(0);
    }
    let chan_ref = args
        .pos(1)
        .ok_or_else(|| "gif <#channel|id> <key> [--reply id]".to_string())?;
    let key = args.pos(2).unwrap_or("");
    let url = map
        .get(key)
        .and_then(|v| v.get("url"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("gif: no \"{key}\" (gif list)"))?;
    send_text(ctx, chan_ref, url, args.flag_str("reply"), false, true, out)
}

pub fn cmd_profile(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let tok = ctx.require_token()?;
    let api = ctx.api(&tok);
    let mut patch = Map::new();
    if let Some(name) = args.flag_str("name") {
        patch.insert("username".into(), Value::String(name.to_string()));
    }
    if let Some(avatar) = args.flag_str("avatar") {
        let ext = Path::new(avatar)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase()
            .replace("jpg", "jpeg");
        let bytes = fs::read(avatar).map_err(|e| format!("{avatar}: {e}"))?;
        let b64 = base64_of(&bytes);
        patch.insert("avatar".into(), Value::String(format!("data:image/{ext};base64,{b64}")));
    }
    if !patch.is_empty() {
        let me = api
            .patch("/users/@me", &Value::Object(patch))?
            .ok_or_else(|| "empty profile response".to_string())?;
        let uname = me.get("username").and_then(Value::as_str).unwrap_or("");
        tell!(out, "profile: {uname}");
    }
    if let Some(nick) = args.flag_str("nick") {
        let guilds = api
            .get("/users/@me/guilds")?
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        for g in guilds {
            let gid = g.get("id").and_then(Value::as_str).unwrap_or("");
            let gname = g.get("name").and_then(Value::as_str).unwrap_or("");
            api.patch(&format!("/guilds/{gid}/members/@me"), &json!({ "nick": nick }))?;
            tell!(out, "nick \"{nick}\" on {gname}");
        }
    }
    Ok(0)
}

pub fn cmd_typo(ctx: &JcCtx, args: &Args, out: Out) -> Result<u8, String> {
    let text = args.pos(1).unwrap_or("привет, щас посмотрю что там у тебя сломалось");
    let rate: f64 = args.pos(2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let mut rnd = || (ctx.rng)();
    for _ in 0..8 {
        tell!(out, "{}", typo::slip(text, rate, &mut rnd));
    }
    Ok(0)
}
