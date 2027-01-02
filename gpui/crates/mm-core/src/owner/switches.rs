//! Which feature each of the owner's channels belongs to, for the signed config's switches
//! (catalog/remote_config.rs). The owner's dispatch ([`crate::owner::Owner::invoke`]) asks this table
//! before any channel runs: a channel whose feature (or whose own `channel:<name>`) the config turned
//! off answers `{ error, off: true }` without running. A channel missing from the table fails the
//! test below, so a new channel cannot slip past the switches.

/// Every name the config may switch off. The first five are the ones 6.10.0 and older read; the
/// rest are ignored by them (remote_config.rs `SWITCHABLE_6_10`).
pub const FEATURES: &[&str] = &[
    "install",
    "cosmetics",
    "voice",
    "report",
    "telemetry",
    "presets",
    "community",
    "likes",
    "follows",
    "profiles",
    "catalog_accounts",
    "sign_in",
    "events",
    "catalog",
    "workshop",
    "recolor",
    "creator",
    "map",
    "preview3d",
    "movies",
    "minigames",
    "item_table",
    "match_mode",
    "shuffle",
    "presence",
];

/// Features the window asks about itself (a 3D view, a tab, a movie), or that are checked where they
/// send in the background, besides or instead of their channels.
pub const WINDOW_OR_BACKGROUND: &[&str] =
    &["report", "telemetry", "follows", "minigames", "item_table", "map", "preview3d", "movies", "catalog"];

/// Channels that can never be switched off, not by a switch and not by `minSupported`: they are the
/// way out of a broken version. Switching mods off and removing them, putting the game back and
/// checking it, updating the app, telling us what broke, the settings, reading what is installed
/// and what the game has, and starting the game. `diag:send` and `crash:send` stay here although
/// "report" can be switched: the report's own check (owner_report.rs) covers that, and the
/// minimum-version lock must never stop somebody from telling us it broke.
pub const ALWAYS: &[&str] = &[
    // switch off and remove
    "mods:setEnabled",
    "mods:setEnabledMany",
    "mods:setMaster",
    "mods:remove",
    "mods:removeMany",
    "mods:removeEverything",
    "mods:externalSetEnabled",
    "mods:externalRemove",
    "mods:switchOffStaleTerrains",
    "mods:dropItemIcons",
    "mods:dropHero",
    "mods:clearPrePatch",
    "packs:setMemberEnabled",
    "packs:removeMember",
    "game:bisectStart",
    "game:bisectRestore",
    "game:bisectState",
    // restore and verify the game
    "patch:state",
    "patch:repairState",
    "patch:repairNow",
    "patch:repairApp",
    "patch:repairSeen",
    "patch:setEnabled",
    "schema:refresh",
    "schema:cancel",
    "game:steamDownloads",
    "game:steamProperties",
    "uninstall:plan",
    "uninstall:run",
    "uninstall:done",
    "uninstall:cancel",
    "tools:remove",
    // the app's own update
    "update:fetchPortable",
    "update:revealPortable",
    "update:install",
    "app:version",
    "app:notes",
    "app:notesSeen",
    "app:stars",
    // report a problem
    "diag:rendererError",
    "diag:export",
    "diag:send",
    "diag:sent",
    "diag:forget",
    "crash:unseen",
    "crash:seen",
    "crash:send",
    // settings
    "settings:get",
    "settings:set",
    "settings:moveLangFiles",
    "settings:detectDota",
    "settings:browseDota",
    "settings:testProxy",
    "beta:state",
    "beta:set",
    "support:state",
    "support:choose",
    "account:signOut",
    "telemetry:preview",
    "telemetry:newId",
    "ui:setZoom",
    "config:state",
    "config:noticeSeen",
    "misc:openLangFolder",
    "misc:openToolsFolder",
    "misc:openExternal",
    "misc:cacheSize",
    "misc:clearCache",
    "misc:openCacheFolder",
    "misc:cacheList",
    "misc:cacheRemove",
    "misc:runTool",
    // read what is installed and what the game has
    "mods:list",
    "mods:masterState",
    "mods:mapsOwner",
    "mods:heroBuilds",
    "mods:parts",
    "mods:exportSingle",
    "mods:unpackToFolder",
    "cosmetics:heroFaces",
    "cosmetics:heroPortraits",
    "cosmetics:heroPortraitsByName",
    "cosmetics:icons",
    "cosmetics:slots",
    "cosmetics:worn",
    "cosmetics:heroNames",
    "cosmetics:pedestals",
    "cosmetics:effects",
    "tools:state",
    // start
    "game:launch",
    "game:leftOver",
    "game:endLeftOver",
];

/// The channels each feature switches off with it.
pub const BY_FEATURE: &[(&str, &[&str])] = &[
    (
        "install",
        &[
            "mods:install",
            "mods:update",
            "mods:importDialog",
            "mods:importFolderDialog",
            "mods:importPaths",
            "mods:importUrl",
            "mods:move",
            "mods:reorder",
            "mods:setParts",
            "mods:splitMod",
            "mods:adoptMod",
            "mods:adoptExternal",
            "mods:adoptFont",
            "mods:adoptCursor",
            "mods:splitExternal",
            "packs:combine",
            "packs:addMembers",
            "packs:extractMembers",
            "packs:disband",
        ],
    ),
    (
        "cosmetics",
        &[
            "cosmetics:pick",
            "cosmetics:pickSet",
            "cosmetics:dressAll",
            "cosmetics:undressAll",
            "cosmetics:wearLook",
            "cosmetics:pickMany",
        ],
    ),
    ("voice", &["sounds:heroes", "sounds:hero", "sounds:add", "sounds:remove"]),
    (
        "presets",
        &[
            "presets:list",
            "presets:save",
            "presets:update",
            "presets:rename",
            "presets:delete",
            "presets:apply",
            "presets:exportPlan",
            "presets:export",
            "presets:shareLink",
            "presets:importDialog",
            "presets:importFile",
            "presets:resolve",
        ],
    ),
    ("community", &["community:list", "community:publish", "community:unpublish", "community:vote", "community:take"]),
    ("likes", &["social:state", "social:mark"]),
    (
        "profiles",
        &[
            "profile:stats",
            "profile:submissions",
            "profile:syncStats",
            "profile:readStats",
            "people:mine",
            "people:save",
            "people:get",
            "badges:events",
            "badges:saveEvent",
            "badges:grant",
            "badges:revoke",
            "badges:setLevel",
        ],
    ),
    (
        "catalog_accounts",
        &["authors:list", "authors:mine", "authors:claim", "authors:unclaim", "authors:pending", "authors:decide"],
    ),
    ("sign_in", &["account:signIn"]),
    (
        "events",
        &[
            "event:giftRedeem",
            "event:rewardsManifest",
            "event:rewardInstall",
            "event:road",
            "event:download",
            "event:state",
            "event:act",
            "badges:claimPumpkin",
            "badges:claimEvent",
            "pumpkin:redeem",
        ],
    ),
    (
        "catalog",
        &[
            "catalog:load",
            "catalog:changed",
            "catalog:downloadCounts",
            "catalog:terrainAges",
            "catalog:patchImpact",
            "catalog:modSounds",
            "catalog:modSound",
        ],
    ),
    ("movies", &["catalog:modMovie", "portraits:state", "portraits:hero", "portraits:set", "media:portrait"]),
    ("preview3d", &["preview3d:pedestalPicture", "preview3d:keepPedestalPicture", "preview3d:modHero"]),
    ("map", &["map:state", "map:install"]),
    (
        "workshop",
        &[
            "hud:state",
            "hud:install",
            "decor:state",
            "decor:install",
            "background:state",
            "background:install",
            "menupanels:state",
            "menupanels:apply",
            "grid:state",
            "grid:apply",
            "grid:remove",
            "grid:all",
            "music:state",
            "music:keep",
            "music:install",
            "rank:state",
            "rank:pictures",
            "rank:install",
            "icons:heroes",
            "icons:hero",
            "icons:pictures",
            "icons:set",
            "icons:clear",
            "itemicons:state",
            "itemicons:set",
            "itemicons:clear",
            "abilitytexts:heroes",
            "abilitytexts:hero",
            "abilitytexts:set",
            "fx:search",
            "fx:heroes",
            "fx:hero",
            "fx:load",
            "fx:preview",
            "fx:install",
            "cursor:state",
            "cursor:install",
            "font:state",
            "font:set",
            "media:background",
            "media:song",
            "compiler:state",
            "compiler:browse",
            "compiler:forget",
            "compiler:check",
            "compiler:keep",
            "compiler:removeKept",
            "compiler:prepare",
            "arcana:state",
            "arcana:install",
            "tools:install",
        ],
    ),
    (
        "recolor",
        &["paint:state", "paint:icons", "paint:parts", "paint:install", "paint:art", "paint:art:base", "paint:art:save"],
    ),
    (
        "creator",
        &[
            "creator:list",
            "creator:accept",
            "creator:history",
            "creator:save",
            "creator:attach",
            "creator:fromRecord",
            "creator:remove",
            "creator:export",
            "creator:upload",
        ],
    ),
    ("match_mode", &["match:state", "match:setEnabled", "match:restart", "match:plan", "match:setPlanStock", "match:setNotify"]),
    ("shuffle", &["shuffle:state", "shuffle:member", "shuffle:setSwitch", "shuffle:roll", "shuffle:setOnClose", "turns:set", "turns:drop"]),
    ("presence", &["presence:view"]),
];

/// What a channel answers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// never switched off
    Always,
    /// off with this feature, or on its own as `channel:<name>`
    Feature(&'static str),
}

/// The channel's gate, or None for a channel the owner does not answer.
pub fn gate_of(channel: &str) -> Option<Gate> {
    if ALWAYS.contains(&channel) {
        return Some(Gate::Always);
    }
    BY_FEATURE.iter().find(|(_, names)| names.contains(&channel)).map(|(f, _)| Gate::Feature(f))
}

/// A channel the config may switch off on its own (`"channel:likes:set"` names `likes:set`).
pub fn switchable_channel(channel: &str) -> bool {
    matches!(gate_of(channel), Some(Gate::Feature(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_channel_has_exactly_one_entry_and_every_entry_is_a_channel() {
        let channels = crate::owner::Owner::channels();
        let mut listed: Vec<&str> = ALWAYS.to_vec();
        listed.extend(BY_FEATURE.iter().flat_map(|(_, names)| names.iter().copied()));
        for c in &channels {
            let n = listed.iter().filter(|l| *l == c).count();
            assert_eq!(n, 1, "{c} is in the switch table {n} times: put it in ALWAYS or under one feature");
        }
        for l in &listed {
            assert!(channels.contains(l), "{l} is in the switch table but the owner has no such channel");
        }
    }

    #[test]
    fn every_feature_is_known_and_the_way_out_cannot_be_switched_off() {
        for (f, _) in BY_FEATURE {
            assert!(FEATURES.contains(f), "{f} is not in FEATURES");
        }
        for f in WINDOW_OR_BACKGROUND {
            assert!(FEATURES.contains(f), "{f} is not in FEATURES");
        }
        for c in ["mods:setEnabled", "mods:remove", "patch:repairNow", "update:install", "diag:send", "settings:set", "game:launch"]
        {
            assert_eq!(gate_of(c), Some(Gate::Always), "{c}");
            assert!(!switchable_channel(c));
        }
        assert_eq!(gate_of("social:mark"), Some(Gate::Feature("likes")));
        assert_eq!(gate_of("no:such"), None);
    }

    #[test]
    fn dispatch_stops_switched_features_single_channels_and_min_supported_but_keeps_always() {
        use crate::owner::{Options, Owner, Shell};
        use serde_json::{json, Value};
        use std::sync::{Arc, Mutex};

        const DAY: f64 = 1_789_560_000_000.;
        #[derive(Default)]
        struct Seen(Mutex<Vec<(String, Value)>>);
        impl Shell for Seen {
            fn event(&self, channel: &str, args: Vec<Value>) {
                self.0.lock().unwrap().push((channel.to_string(), args.into_iter().next().unwrap_or(Value::Null)));
            }
            fn request(&self, _method: &str, _args: Vec<Value>) -> Result<Value, String> {
                Ok(Value::Null)
            }
        }

        let ud = std::env::temp_dir().join(format!("mm-switches-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), r#"{"uiLang":"en"}"#).unwrap();
        let cfg = json!({
            "fetchedAt": DAY,
            "features": {
                "presets": { "off": true, "ru": "Presets paused", "en": "Presets paused" },
                "voice": { "off": true, "ru": "", "en": "" },
                "follows": { "off": true, "ru": "Follows paused", "en": "Follows paused" },
                "item_table": { "off": true, "ru": "Table paused", "en": "Table paused" },
                "channel:social:mark": { "off": true, "ru": "Marks only", "en": "Marks only" },
                "channel:mods:remove": { "off": true, "ru": "No", "en": "No" },
            },
            "minSupported": { "version": "6.12.0", "en": "Update now", "ru": "Update now" },
        });
        std::fs::write(ud.join("remote-config.json"), cfg.to_string()).unwrap();

        let seen = Arc::new(Seen::default());
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "6.11.0".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| false),
                now: || DAY,
            },
            seen.clone(),
        );

        // switched-off feature answers { error, off: true } with the config's text
        let r = o.invoke("presets:list", &[]).unwrap().unwrap();
        assert_eq!(r, json!({ "error": "Presets paused", "off": true }));

        // empty note falls back to "Временно отключено" (or its translation for the active lang)
        let r = o.invoke("sounds:heroes", &[]).unwrap().unwrap();
        assert_eq!(r["off"], json!(true));
        assert!(matches!(r["error"].as_str(), Some("Временно отключено" | "Switched off for now" | "暂时关闭")), "{r}");

        // single-channel switch stops only that channel, sibling keeps running
        let r = o.invoke("social:mark", &[json!("like"), json!("a/b"), json!(true)]).unwrap().unwrap();
        assert_eq!(r, json!({ "error": "Marks only", "off": true }));
        let state = o.invoke("social:state", &[json!(false)]).unwrap().unwrap();
        assert!(state.get("off").is_none(), "sibling channel still runs: {state}");

        // item_table blocks turning the patch ON, not OFF
        let on = o.invoke("patch:setEnabled", &[json!(true)]).unwrap().unwrap();
        assert_eq!(on, json!({ "error": "Table paused", "off": true }));
        let off = o.invoke("patch:setEnabled", &[json!(false)]).unwrap().unwrap();
        assert!(off.get("off").is_none(), "turning item table off is always allowed: {off}");

        // minSupported does not lock before the update check knows a newer version
        assert!(o.required().is_none());
        let before_lock = o.invoke("shuffle:state", &[]).unwrap().unwrap();
        assert!(before_lock.get("off").is_none(), "{before_lock}");

        // once the update check finds 6.12.0, minSupported locks and emits config:changed
        o.set_newest("6.12.0");
        assert!(o.required().is_some());
        assert!(seen.0.lock().unwrap().iter().any(|(ch, v)| ch == "config:changed" && v["required"]["version"] == "6.12.0"));
        let locked = o.invoke("shuffle:state", &[]).unwrap().unwrap();
        assert_eq!(locked["off"], json!(true));
        assert_eq!(locked["error"], json!("Update now"));
        assert_eq!(locked["required"]["version"], json!("6.12.0"));
        assert!(!crate::owner::owner_telemetry::on(&o));

        // Always channels still run under minSupported and under a channel:mods:remove attempt
        let ver = o.invoke("app:version", &[]).unwrap().unwrap();
        assert_eq!(ver, json!("6.11.0"));
        let list = o.invoke("mods:list", &[]).unwrap().unwrap();
        assert!(list.get("off").is_none(), "{list}");
        let cfg_state = o.invoke("config:state", &[]).unwrap().unwrap();
        assert_eq!(cfg_state["required"]["version"], json!("6.12.0"));
        assert_eq!(cfg_state["off"]["presets"], json!("Presets paused"));
        assert_eq!(cfg_state["off"]["channel:social:mark"], json!("Marks only"));
        assert!(cfg_state["off"].get("channel:mods:remove").is_none());

        drop(o);
        let _ = std::fs::remove_dir_all(&ud);
    }

    #[test]
    fn follows_switch_stops_follow_but_not_like() {
        use crate::owner::{Options, Owner, Shell};
        use serde_json::{json, Value};
        use std::sync::Arc;

        struct Quiet;
        impl Shell for Quiet {
            fn event(&self, _: &str, _: Vec<Value>) {}
            fn request(&self, _: &str, _: Vec<Value>) -> Result<Value, String> {
                Ok(Value::Null)
            }
        }
        let ud = std::env::temp_dir().join(format!("mm-follows-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), r#"{"uiLang":"en"}"#).unwrap();
        std::fs::write(
            ud.join("remote-config.json"),
            json!({ "features": { "follows": { "off": true, "ru": "Follows paused", "en": "Follows paused" } } }).to_string(),
        )
        .unwrap();
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "6.11.0".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| false),
                now: crate::net_fetch::now_ms,
            },
            Arc::new(Quiet),
        );
        let follow = o.invoke("social:mark", &[json!("follow"), json!("author"), json!(true)]).unwrap().unwrap();
        assert_eq!(follow, json!({ "error": "Follows paused", "off": true }));
        let like = o.invoke("social:mark", &[json!("like"), json!("a/b"), json!(true)]).unwrap().unwrap();
        assert!(like.get("off").is_none(), "like is not stopped by follows switch: {like}");
        drop(o);
        let _ = std::fs::remove_dir_all(&ud);
    }
}
