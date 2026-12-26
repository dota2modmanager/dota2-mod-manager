//! Register the preset Discord bot's application commands (`mm-ci preset-bot-register`).
//!
//! Replaces `tools/preset-bot/register.mjs`. Never prints `DISCORD_BOT_TOKEN`.

use serde_json::{json, Value};

use crate::dota_watch::http::{Http, UreqHttp};
use crate::Out;

/// The commands registered with Discord, with Russian names and descriptions.
pub fn commands() -> Value {
    json!([
        {
            "type": 1,
            "name": "preset",
            "name_localizations": { "ru": "пресет" },
            "description": "Show what is in a Dota 2 Mod Manager preset link",
            "description_localizations": { "ru": "Показать, что внутри ссылки на пресет Dota 2 Mod Manager" },
            "options": [{
                "type": 3,
                "name": "link",
                "name_localizations": { "ru": "ссылка" },
                "description": "The preset link",
                "description_localizations": { "ru": "Ссылка на пресет" },
                "required": true
            }],
            "integration_types": [0, 1],
            "contexts": [0, 1, 2]
        },
        {
            "type": 3,
            "name": "Show preset",
            "name_localizations": { "ru": "Показать пресет" },
            "integration_types": [0, 1],
            "contexts": [0, 1, 2]
        }
    ])
}

fn scrub(msg: String, token: &str) -> String {
    if token.is_empty() {
        msg
    } else {
        msg.replace(token, "[redacted]")
    }
}

pub fn run_with(app_id: Option<&str>, token: Option<&str>, http: &dyn Http, out: Out) -> Result<u8, String> {
    let (Some(app), Some(token)) = (app_id.filter(|s| !s.is_empty()), token.filter(|s| !s.is_empty())) else {
        return Err("Set DISCORD_APP_ID and DISCORD_BOT_TOKEN.".into());
    };
    let cmds = commands();
    let count = cmds.as_array().map_or(0, Vec::len);
    let body = serde_json::to_vec(&cmds).map_err(|e| e.to_string())?;
    let auth = format!("Bot {token}");
    let url = format!("https://discord.com/api/v10/applications/{app}/commands");
    let res = http
        .request(
            "discord register commands",
            "PUT",
            &url,
            &[("authorization", auth.as_str()), ("content-type", "application/json")],
            Some(&body),
        )
        .map_err(|e| scrub(e, token))?;
    if res.ok() {
        tell!(out, "registered {count} commands");
        Ok(0)
    } else {
        let text = scrub(String::from_utf8_lossy(&res.body).into_owned(), token);
        tell!(out, "Discord said {}: {text}", res.status);
        Ok(1)
    }
}

pub fn run(_args: &[String], out: Out) -> Result<u8, String> {
    let app = std::env::var("DISCORD_APP_ID").ok();
    let token = std::env::var("DISCORD_BOT_TOKEN").ok();
    let http = UreqHttp::new();
    run_with(app.as_deref(), token.as_deref(), &http, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dota_watch::http::Response;
    use std::cell::RefCell;

    struct FakeHttp {
        last_url: RefCell<String>,
        last_body: RefCell<Vec<u8>>,
        reply: Response,
    }

    impl Http for FakeHttp {
        fn request(
            &self,
            _what: &str,
            method: &str,
            url: &str,
            headers: &[(&str, &str)],
            body: Option<&[u8]>,
        ) -> Result<Response, String> {
            assert_eq!(method, "PUT");
            assert!(headers
                .iter()
                .any(|(k, v)| *k == "authorization" && v.starts_with("Bot ")));
            *self.last_url.borrow_mut() = url.into();
            *self.last_body.borrow_mut() = body.unwrap_or_default().to_vec();
            Ok(self.reply.clone())
        }
    }

    // Ported from test/preset-bot.test.ts
    #[test]
    fn the_commands_are_a_slash_command_with_a_link_and_a_message_command() {
        let cmds = commands();
        let arr = cmds.as_array().unwrap();
        let summary: Vec<(i64, &str)> = arr
            .iter()
            .map(|c| (c["type"].as_i64().unwrap(), c["name"].as_str().unwrap()))
            .collect();
        assert_eq!(summary, vec![(1, "preset"), (3, "Show preset")]);
        assert_eq!(arr[0]["options"][0]["required"], Value::Bool(true));
    }

    #[test]
    fn registers_commands_and_handles_errors_without_leaking_token() {
        let http = FakeHttp {
            last_url: RefCell::new(String::new()),
            last_body: RefCell::new(Vec::new()),
            reply: Response {
                status: 200,
                body: b"[]".to_vec(),
            },
        };
        let mut out = Vec::new();
        assert_eq!(
            run_with(Some("12345"), Some("secret-bot-token"), &http, &mut out).unwrap(),
            0
        );
        assert_eq!(String::from_utf8(out).unwrap(), "registered 2 commands\n");
        assert_eq!(
            *http.last_url.borrow(),
            "https://discord.com/api/v10/applications/12345/commands"
        );
        let sent: Value = serde_json::from_slice(&http.last_body.borrow()).unwrap();
        assert_eq!(sent, commands());

        let fail_http = FakeHttp {
            last_url: RefCell::new(String::new()),
            last_body: RefCell::new(Vec::new()),
            reply: Response {
                status: 401,
                body: b"bad token secret-bot-token".to_vec(),
            },
        };
        let mut out2 = Vec::new();
        assert_eq!(
            run_with(Some("12345"), Some("secret-bot-token"), &fail_http, &mut out2).unwrap(),
            1
        );
        let printed = String::from_utf8(out2).unwrap();
        assert!(printed.starts_with("Discord said 401:"));
        assert!(!printed.contains("secret-bot-token"));

        let mut out3 = Vec::new();
        let err = run_with(None, Some("tok"), &http, &mut out3).unwrap_err();
        assert_eq!(err, "Set DISCORD_APP_ID and DISCORD_BOT_TOKEN.");
    }
}
