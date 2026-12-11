//! The event's channels for the window: the gift key from the site's mini game
//! (catalog/event_gift.rs), the rewards manifest (catalog/event_rewards.rs) and a reward's install.
//! The road's count (catalog/event_road.rs) and the game itself — its state and one move at a time
//! (catalog/event_game.rs) — are the event Worker's; these channels only carry the window's asks.
//!
//! The calls reach the network off the lock: the lock is held only to copy the session, the
//! build's app token, the network client and the rewards service out of Core. A reward's install
//! is the catalog's own (mods:install), so the slots, the shared pack, the write jail and the
//! transaction are the ones every mod goes through; the record is then marked with its reward id
//! so the shelf knows it after a restart.

use serde_json::{json, Value};

use crate::i18n::t;
use crate::installer::Installer;
use crate::owner::{arg, Owner, R};

pub const CHANNELS: &[&str] = &[
    "event:giftRedeem",
    "event:rewardsManifest",
    "event:rewardInstall",
    "event:road",
    "event:download",
    "event:state",
    "event:act",
];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| answer(o, channel, args))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> R {
    Ok(match channel {
        "event:giftRedeem" => {
            let typed = crate::js::string(&arg(args, 0));
            let (net, session, token) = {
                let c = o.core();
                (c.net.clone(), c.social.session_token(), c.app_token.clone())
            };
            crate::event_gift::redeem(&net, crate::event_gift::EVENT_API, session.as_deref(), token.as_deref(), &typed)
        }
        // the road's count from the event's Worker (catalog/event_road.rs); the call is off the lock
        "event:road" => {
            let net = o.core().net.clone();
            crate::event_road::road(&net, crate::event_gift::EVENT_API)
        }
        "event:download" => {
            let key = crate::js::string(&arg(args, 0));
            let (net, session, token) = {
                let c = o.core();
                (c.net.clone(), c.social.session_token(), c.app_token.clone())
            };
            crate::event_road::hit(&net, crate::event_gift::EVENT_API, session.as_deref(), token.as_deref(), &key)
        }
        // the game's state and one move, from the event's Worker (catalog/event_game.rs); off the lock
        "event:state" => {
            let (net, session) = {
                let c = o.core();
                (c.net.clone(), c.social.session_token())
            };
            crate::event_game::state(&net, crate::event_gift::EVENT_API, session.as_deref())
        }
        "event:act" => {
            let action = crate::js::string(&arg(args, 0));
            let body = arg(args, 1);
            let (net, session, token) = {
                let c = o.core();
                (c.net.clone(), c.social.session_token(), c.app_token.clone())
            };
            crate::event_game::act(
                &net,
                crate::event_gift::EVENT_API,
                session.as_deref(),
                token.as_deref(),
                &action,
                &body,
            )
        }
        "event:rewardsManifest" => {
            let (net, rewards) = {
                let c = o.core();
                (c.net.clone(), c.event_rewards.clone())
            };
            match rewards.list(&net) {
                Ok(mods) => json!({ "ok": true, "mods": mods }),
                Err(e) => json!({ "error": e }),
            }
        }
        "event:rewardInstall" => {
            let payload = arg(args, 0);
            reward_install(o, payload.get("id").and_then(Value::as_str).unwrap_or(""))
        }
        other => return Err(format!("no handler for {other}")),
    })
}

/// One reward, installed as a catalog mod: the archive is fetched to the manifest's own sha256
/// first (catalog/event_rewards.rs), then mods:install does the install itself and finds the
/// archive in the download cache. The record gets the mark the shelf reads (`event:<id>`).
fn reward_install(o: &Owner, id: &str) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let run = || -> Result<Value, String> {
        let (net, rewards, ud) = {
            let c = o.core();
            (c.net.clone(), c.event_rewards.clone(), c.user_data.clone())
        };
        let entries = rewards.manifest(&net)?;
        let entry = entries
            .iter()
            .find(|e| e.get("id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| t("Награда не найдена", &[]))?;
        let kind = entry.get("kind").map(crate::js::string).unwrap_or_default();
        let name = entry.get("name").and_then(|n| n.get("en")).map(crate::js::string).unwrap_or_default();
        let mark = format!("event:{id}");
        {
            let c = o.core();
            let (kv, nv) = (json!(kind), json!(name));
            if c.library.find_by_key(&kv, &nv, None).is_some()
                || crate::owner_packs::packed(&c.library, &kv, &nv, None).is_some()
                || c.library.list().iter().any(|r| r.get("source").and_then(Value::as_str) == Some(mark.as_str()))
            {
                return Ok(json!({ "error": t("Уже установлено", &[]), "already": true }));
            }
        }
        // a reward with nowhere to go does not cost a download first
        o.core().installer.require_game_folder()?;
        // the fetch runs without the lock, into the same download cache mods:install reads by name
        let inst = Installer::new(None, "").with_user_data(&ud);
        if let Err(e) = crate::event_rewards::fetch(&net, &inst, entry, &mut |evt| o.progress(evt)) {
            o.progress(json!({ "type": "error", "label": name, "message": e }));
            return Err(e);
        }
        let payload =
            json!({ "categoryId": kind, "name": name, "fileRef": entry["file"], "preview": entry["preview"] });
        let mut out = o
            .invoke("mods:install", std::slice::from_ref(&payload))
            .unwrap_or_else(|| Err("no handler for mods:install".into()))?;
        if out.get("error").is_some() {
            return Ok(out);
        }
        // the mark is the shelf's way to know its reward after a restart; the install's own
        // transaction has already landed, and a record without it is still found by kind and name
        if let Some(rid) = out.get("record").and_then(|r| r.get("id")).cloned() {
            let mut c = o.core();
            if let Some(rec) = c.library.update(&rid, &json!({ "source": mark }), None).map_err(|e| e.to_string())? {
                out["record"] = rec;
            }
        }
        Ok(out)
    };
    match run() {
        Ok(v) => v,
        Err(e) => json!({ "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner::{Options, Shell};
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Quiet {
        events: Mutex<Vec<Value>>,
    }
    impl Shell for Quiet {
        fn event(&self, _channel: &str, args: Vec<Value>) {
            self.events.lock().unwrap().extend(args);
        }
        fn request(&self, _method: &str, _args: Vec<Value>) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }

    /// A host on a local port that answers every GET with the same body (event_rewards.rs tests).
    fn fake_host(body: Vec<u8>) -> (String, Arc<AtomicU64>) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/reward-one.zip", server.local_addr().unwrap());
        let asked = Arc::new(AtomicU64::new(0));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for sock in server.incoming() {
                let Ok(mut sock) = sock else { continue };
                // the whole request before answering: closing with unread bytes makes Windows
                // reset the connection, and the client loses the answer it was owed
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = sock.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                seen.fetch_add(1, Ordering::SeqCst);
                let _ = sock.write_all(
                    format!("HTTP/1.1 200 X\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes(),
                );
                let _ = sock.write_all(&body);
            }
        });
        (url, asked)
    }

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(bytes);
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// An owner over an empty sandbox game, its rewards manifest seeded with one entry whose
    /// archive the local host serves. The preview is the CDN's own webp: it is only kept, never fetched.
    fn fixture() -> (Arc<Owner>, std::path::PathBuf, Arc<AtomicU64>) {
        let root = std::env::temp_dir().join(format!("mm-owner-event-{}", uuid::Uuid::new_v4().simple()));
        let (ud, game) = (root.join("ud"), root.join("game"));
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string())
            .unwrap();
        let vpk = crate::vpk::build(&[crate::vpk::entry_at("materials/reward.vtex_c", b"reward".to_vec().into())]);
        let zip = crate::safe_zip::write_zip(&[("Mod/pak40_dir.vpk".into(), vpk)]).unwrap();
        let (url, asked) = fake_host(zip.clone());
        let entry = json!({
            "id": "reward-one", "name": { "en": "Reward One", "ru": "Награда" }, "kind": "wards",
            "file": url, "preview": "https://cdn.dota2modmanager.com/events/winter/reward-one.webp",
            "size": zip.len(), "sha256": sha256(&zip),
        });
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "9.9.9".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| false),
                now: crate::net_fetch::now_ms,
            },
            Arc::new(Quiet::default()),
        );
        o.core().event_rewards.seed(vec![entry]);
        (o, root, asked)
    }

    /// The owner's decision (gift-reveal spec, section 5): the installed record carries the
    /// manifest's name and its webp preview, and mods:list hands both to the window as they are.
    #[test]
    fn an_installed_reward_is_listed_with_the_manifests_name_and_preview() {
        let (o, root, asked) = fixture();
        let answer = o.invoke("event:rewardInstall", &[json!({ "id": "reward-one" })]).unwrap().unwrap();
        assert_eq!(answer["ok"], json!(true), "{answer}");
        let rec = &answer["record"];
        assert_eq!(rec["name"], json!("Reward One"));
        assert_eq!(rec["categoryId"], json!("wards"));
        assert_eq!(rec["preview"], json!("https://cdn.dota2modmanager.com/events/winter/reward-one.webp"));
        assert_eq!(rec["source"], json!("event:reward-one"));
        assert_eq!(asked.load(Ordering::SeqCst), 1, "the archive is fetched once");
        // what the window reads: the same name and the same https preview, nothing downloaded for it
        let listed = o.invoke("mods:list", &[]).unwrap().unwrap();
        let row = listed["installed"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == rec["id"])
            .expect("the reward is listed");
        assert_eq!(row["name"], json!("Reward One"));
        assert_eq!(row["preview"], json!("https://cdn.dota2modmanager.com/events/winter/reward-one.webp"));
        assert_eq!(row["source"], json!("event:reward-one"));
        // a second ask is answered from the library, without another download
        let again = o.invoke("event:rewardInstall", &[json!({ "id": "reward-one" })]).unwrap().unwrap();
        assert_eq!(again["already"], json!(true), "{again}");
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        o.settled();
        let _ = std::fs::remove_dir_all(&root);
    }
}
