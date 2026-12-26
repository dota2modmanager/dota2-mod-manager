//! Jean Claude (`mm-ci jc <command>`): Discord REST API CLI for chatting, syncing, searching
//! and watching channels.
//!
//! Replaces `tools/jean-claude/{jc,typo}.mjs`. Uses the exact same data folder (`$JC_HOME`,
//! `%LOCALAPPDATA%\JeanClaude` or `~/.local/JeanClaude`) and cache format (`channels.json`,
//! `state.json`, `cache/<id>.jsonl`, `watch-<id>.json`).

pub mod api;
pub mod cache;
pub mod commands;
#[cfg(test)]
mod tests;
pub mod typo;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use crate::dota_watch::http::{Http, UreqHttp};
use crate::js::now_utc_ms;
use crate::repo::repo_root;
use crate::Out;

const USAGE: &str = "\
Jean Claude - a Discord bot that a Claude Code session drives over the REST API.
No gateway, no daemon: every command is one REST round and exits (watch is the one long-running loop).
Data (token, message cache, downloads, watch state) lives outside the repo, in
%LOCALAPPDATA%\\JeanClaude (Windows), ~/.local/JeanClaude elsewhere, or $JC_HOME. See README.md.

  mm-ci jc whoami
  mm-ci jc invite                 -> invite link for the server owner
  mm-ci jc servers                -> guilds, channels, threads (cached for name lookup)
  mm-ci jc sync [--days 30]       -> pull new messages of every readable channel into the cache
  mm-ci jc read <#name|id> [--last 50] [--since 3d]
  mm-ci jc dump [--since 7d] [--max 400]   -> all channels, compact, for analysis
  mm-ci jc search <regex> [--since 30d]
  mm-ci jc corpus <userId> [--since 365d] [--out file]   -> one person's short messages with reply context (voice training)
  mm-ci jc download <messageId>   -> attachments to downloads/<id>/ (untrusted data, never run)
  mm-ci jc download-all [--since 7d]  -> attachments of every cached message since then
  mm-ci jc send <#name|id> \"text\" [--reply <messageId>] [--chat] [--no-typo]
  mm-ci jc react <#name|id> <messageId> <emoji...>
  mm-ci jc gif list | gif <#name|id> <key> [--reply <messageId>]
  mm-ci jc watch <#name|id> [--every 6]   -> one line per message addressed to the bot (run under Monitor)
  mm-ci jc review <#name|id> [--limit 300]  -> bot's replies with reactions (what landed)
  mm-ci jc profile [--name X] [--avatar file.png] [--nick X]";

#[derive(Debug, Clone)]
pub enum FlagVal {
    Bool,
    Str(String),
}

#[derive(Debug, Clone)]
pub struct Args {
    pub pos: Vec<String>,
    pub flags: HashMap<String, FlagVal>,
}

impl Args {
    pub fn parse(argv: &[String]) -> Self {
        let mut pos = Vec::new();
        let mut flags = HashMap::new();
        let mut i = 0;
        while i < argv.len() {
            let a = &argv[i];
            if let Some(k) = a.strip_prefix("--") {
                if let Some(next) = argv.get(i + 1).filter(|v| !v.starts_with("--")) {
                    flags.insert(k.to_string(), FlagVal::Str(next.clone()));
                    i += 2;
                } else {
                    flags.insert(k.to_string(), FlagVal::Bool);
                    i += 1;
                }
            } else {
                pos.push(a.clone());
                i += 1;
            }
        }
        Self { pos, flags }
    }

    pub fn pos(&self, idx: usize) -> Option<&str> {
        self.pos.get(idx).map(String::as_str)
    }

    pub fn pos_from(&self, idx: usize) -> &[String] {
        self.pos.get(idx..).unwrap_or(&[])
    }

    pub fn flag_str(&self, key: &str) -> Option<&str> {
        match self.flags.get(key) {
            Some(FlagVal::Str(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn has_flag(&self, key: &str) -> bool {
        self.flags.contains_key(key)
    }
}

pub struct JcCtx<'a> {
    pub paths: cache::Paths,
    pub gifs_path: PathBuf,
    pub env_token: Option<String>,
    pub http: &'a dyn Http,
    pub now_ms: &'a dyn Fn() -> i64,
    pub sleep_ms: &'a dyn Fn(u64),
    pub rng: &'a dyn Fn() -> f64,
}

impl<'a> JcCtx<'a> {
    pub fn require_token(&self) -> Result<String, String> {
        if let Some(ref t) = self.env_token {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                return Ok(trimmed.to_string());
            }
        }
        let f = self.paths.home.join("token.txt");
        if f.exists() {
            let raw = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Ok(trimmed.to_string());
            }
        }
        Err(format!(
            "No token. Put the bot token into {} (one line) or set DISCORD_BOT_TOKEN.",
            f.display()
        ))
    }

    pub fn api<'b>(&'b self, token: &'b str) -> api::DiscordApi<'b> {
        api::DiscordApi {
            http: self.http,
            token,
            sleep_ms: self.sleep_ms,
        }
    }
}

pub fn run_with(args: &[String], ctx: &JcCtx, out: Out) -> Result<u8, String> {
    fs::create_dir_all(&ctx.paths.cache).map_err(|e| format!("{}: {e}", ctx.paths.cache.display()))?;
    let parsed = Args::parse(args);
    let Some(cmd) = parsed.pos(0) else {
        tell!(out, "{USAGE}");
        return Ok(0);
    };
    match cmd {
        "whoami" => commands::cmd_whoami(ctx, out),
        "invite" => commands::cmd_invite(ctx, out),
        "servers" => commands::cmd_servers(ctx, out),
        "sync" => commands::cmd_sync(ctx, &parsed, out),
        "read" => commands::cmd_read(ctx, &parsed, out),
        "dump" => commands::cmd_dump(ctx, &parsed, out),
        "search" => commands::cmd_search(ctx, &parsed, out),
        "corpus" => commands::cmd_corpus(ctx, &parsed, out),
        "download" => commands::cmd_download(ctx, &parsed, out),
        "download-all" => commands::cmd_download_all(ctx, &parsed, out),
        "send" => commands::cmd_send(ctx, &parsed, out),
        "watch" => commands::cmd_watch(ctx, &parsed, out),
        "review" => commands::cmd_review(ctx, &parsed, out),
        "react" => commands::cmd_react(ctx, &parsed, out),
        "gif" => commands::cmd_gif(ctx, &parsed, out),
        "profile" => commands::cmd_profile(ctx, &parsed, out),
        "typo" => commands::cmd_typo(ctx, &parsed, out),
        _ => {
            tell!(out, "{USAGE}");
            Ok(1)
        }
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let paths = cache::Paths::from_home(cache::Paths::default_home());
    let gifs_path = repo_root()
        .map(|r| r.join("tools").join("jean-claude").join("gifs.json"))
        .unwrap_or_else(|_| PathBuf::from("tools/jean-claude/gifs.json"));
    let http = UreqHttp::new();
    let sleep_fn = |ms: u64| thread::sleep(Duration::from_millis(ms));
    let ctx = JcCtx {
        paths,
        gifs_path,
        env_token: std::env::var("DISCORD_BOT_TOKEN").ok(),
        http: &http,
        now_ms: &now_utc_ms,
        sleep_ms: &sleep_fn,
        rng: &typo::random_f64,
    };
    run_with(args, &ctx, out)
}
