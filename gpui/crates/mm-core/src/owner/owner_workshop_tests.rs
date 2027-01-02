//! End-to-end tests of every Workshop editor's install and remove channels, driven with the exact
//! JSON shapes the GPUI pages send, against a disposable fake game folder in temp.

#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine;
use serde_json::{json, Value};

use crate::owner::channel_args::check_args;
use crate::owner::{Options, Owner, Shell};
use crate::vpk::{entry_at, Entry, Index};

struct Told;
impl Shell for Told {
    fn event(&self, _: &str, _: Vec<Value>) {}
    fn request(&self, _: &str, _: Vec<Value>) -> Result<Value, String> {
        Ok(Value::Null)
    }
}

struct FakeGame {
    o: Arc<Owner>,
    root: PathBuf,
    game: PathBuf,
}

impl Drop for FakeGame {
    fn drop(&mut self) {
        self.o.settled();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl FakeGame {
    fn new(name: &str, pak_entries: &[Entry]) -> Self {
        let root = std::env::temp_dir().join(format!("mm-ws-{name}-{}", uuid::Uuid::new_v4().simple()));
        let (ud, game) = (root.join("ud"), root.join("game"));
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::create_dir_all(game.join("bin").join("win64")).unwrap();
        std::fs::write(game.join("dota").join("gameinfo.gi"), b"").unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(pak_entries)).unwrap();
        std::fs::write(game.join("bin").join("win64").join("resourcecompiler.exe"), b"").unwrap();
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string())
            .unwrap();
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
            Arc::new(Told),
        );
        FakeGame { o, root, game }
    }

    /// Validate with `channel_args::check_args` and invoke through `Owner::invoke`, asserting no error.
    fn call(&self, channel: &str, args: Vec<Value>) -> Value {
        assert_eq!(check_args(channel, &args), None, "channel_args rejected {channel}: {args:?}");
        let res = self.o.invoke(channel, &args).unwrap_or_else(|| panic!("no handler for {channel}")).unwrap();
        assert!(res.get("error").is_none(), "{channel} returned error: {res}");
        res
    }

    /// Disk path of the single pak installed by `record`.
    fn pak_path(&self, record: &Value) -> PathBuf {
        let rel = record["files"][0]["relPath"].as_str().expect("record has a pak file");
        let c = self.o.core();
        c.installer.lang_file_on_disk(rel).unwrap()
    }
}

fn b64(bytes: &[u8]) -> Value {
    json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(bytes) })
}

/// Minimal compiled Panorama style (`vcss_c`, version 3) holding `css`.
fn fake_vcss(css: &str) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&0u32.to_le_bytes()); // crc
    data.extend_from_slice(&0u16.to_le_bytes()); // image count
    data.extend_from_slice(css.as_bytes());
    let mut file = crate::resource::made(&[("DATA", data)]);
    file[6..8].copy_from_slice(&3u16.to_le_bytes());
    file
}

/// Minimal compiled Panorama script (`vjs_c`, version 4) holding `js`.
fn fake_vjs(js: &str) -> Vec<u8> {
    let mut file = crate::resource::made(&[("DATA", js.as_bytes().to_vec())]);
    file[6..8].copy_from_slice(&4u16.to_le_bytes());
    file
}

fn kv_str(s: &str) -> crate::kv3::Node {
    crate::kv3::Node::new(crate::kv3::Value::Str(s.to_string()))
}

fn kv_obj(pairs: Vec<(&str, crate::kv3::Node)>) -> crate::kv3::Node {
    crate::kv3::Node::new(crate::kv3::Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<indexmap::IndexMap<_, _>>().into()))
}

fn kv_arr(items: Vec<crate::kv3::Node>) -> crate::kv3::Node {
    crate::kv3::Node::new(crate::kv3::Value::Array { items, element: None, ty: 8 })
}

fn kv_f32(v: f32) -> crate::kv3::Node {
    crate::kv3::Node::new(crate::kv3::Value::Number { ty: 19, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) })
}

fn kv_i64(v: i64) -> crate::kv3::Node {
    crate::kv3::Node::new(crate::kv3::Value::Number { ty: 3, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) })
}

/// Minimal compiled Panorama layout (`vxml_c`) whose `LaCo` block is a KV3 AST (`m_AST.m_pRoot`).
fn fake_vxml(panel_name: &str) -> Vec<u8> {
    let kv = crate::kv3::Block::made(kv_obj(vec![(
        "m_AST",
        kv_obj(vec![(
            "m_pRoot",
            kv_obj(vec![
                ("eType", kv_str("ROOT")),
                (
                    "vecChildren",
                    kv_arr(vec![kv_obj(vec![
                        ("eType", kv_str("PANEL")),
                        ("name", kv_str(panel_name)),
                        ("vecChildren", kv_arr(vec![])),
                    ])]),
                ),
            ]),
        )]),
    )]));
    let laco = crate::kv3::write(&kv).unwrap();
    let mut file = crate::resource::made(&[("LaCo", laco)]);
    file[6..8].copy_from_slice(&1u16.to_le_bytes());
    file
}

/// Minimal PNG-backed `vtex_c`: DATA header (width at 20, height at 22) followed by PNG bytes.
fn fake_png_vtex(w: u16, h: u16) -> Vec<u8> {
    let png = crate::png_strip::encode_png(w as u32, h as u32, &vec![180u8; w as usize * h as usize * 4]);
    let mut data = vec![0u8; 32];
    data[20..22].copy_from_slice(&w.to_le_bytes());
    data[22..24].copy_from_slice(&h.to_le_bytes());
    let mut header = crate::resource::made(&[("DATA", data)]);
    let header_len = header.len() as u32;
    header[0..4].copy_from_slice(&header_len.to_le_bytes());
    header.extend_from_slice(&png);
    header
}

/// Minimal `.vpcf_c` with a KV3 radius + colour so both `fx:install` and `arcana:install` edit it.
fn fake_vpcf() -> Vec<u8> {
    let kv = crate::kv3::Block::made(kv_obj(vec![
        ("m_flConstantRadius", kv_f32(12.0)),
        ("m_ConstantColor", kv_arr(vec![kv_i64(255), kv_i64(60), kv_i64(40), kv_i64(255)])),
        ("m_Initializers", kv_arr(vec![kv_obj(vec![
            ("_class", kv_str("C_INIT_RandomRadius")),
            ("m_flRadiusMin", kv_f32(10.0)),
            ("m_flRadiusMax", kv_f32(20.0)),
        ])])),
    ]));
    let data = crate::kv3::write(&kv).unwrap();
    crate::resource::made(&[("DATA", data)])
}

/// Minimal 16-bit PCM WAV at 44100 Hz (valid for `wav_problem` and `song_kind`).
#[cfg(windows)]
fn fake_wav(channels: u16, frames: usize) -> Vec<u8> {
    let rate = 44100u32;
    let data_bytes = frames * 2 * channels as usize;
    let mut w = b"RIFF".to_vec();
    w.extend_from_slice(&(36 + data_bytes as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&channels.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2 * channels as u32).to_le_bytes());
    w.extend_from_slice(&(2 * channels).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    w.extend(vec![0u8; data_bytes]);
    w
}

/// Minimal valid VP9 WebM header accepted by `menu_background::webm_problem`.
fn fake_webm() -> Vec<u8> {
    let mut b = vec![0x1a, 0x45, 0xdf, 0xa3];
    b.extend_from_slice(b"____webm____V_VP9____");
    b.resize(128, 0);
    b
}

#[test]
fn hud_editor_install_writes_pak_and_remove_cleans_it() {
    let f = FakeGame::new("hud", &[entry_at(crate::hud_scale::STYLE, fake_vcss(".Old { width: 10px; }").into())]);
    // exact shape sent by ed_hud.rs::hud_install
    let parts = json!([{ "id": "topbar", "scale": 90, "x": 10, "y": -5, "opacity": 80, "tint": "#ff0000", "hidden": true }]);
    let r = f.call("hud:install", vec![parts]);
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists(), "hud pak not written");
    let ix = Index::open(&pak).unwrap();
    let paths: Vec<String> = ix.paths().map(str::to_string).collect();
    assert_eq!(paths, vec![crate::hud_scale::STYLE]);
    let (_, css) = crate::panorama_files::read_style(&ix.read(crate::hud_scale::STYLE).unwrap().unwrap()).unwrap();
    assert!(css.contains("#topbar") && css.contains("ui-scale: 90%"));

    let id = r["record"]["id"].clone();
    f.call("mods:remove", vec![id]);
    assert!(!pak.exists(), "hud pak was not removed");
}

#[test]
fn background_studio_install_update_and_remove() {
    use crate::menu_background::{DASHBOARD, LAST_MATCH, MANAGER, MOVIE};
    let f = FakeGame::new(
        "bg",
        &[
            entry_at(DASHBOARD, fake_vxml("DOTADashboardBackgroundManager").into()),
            entry_at(MANAGER, fake_vxml("DOTADashboardBackgroundManager").into()),
            entry_at(LAST_MATCH, fake_vxml("DOTADashboardBackgroundLastMatch").into()),
        ],
    );
    // exact shape sent by studio_background.rs::studio_bg_install (new file, then look-only update)
    let r = f.call("background:install", vec![b64(&fake_webm()), json!("bg.webm"), json!(0.2), json!(4)]);
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    for p in [DASHBOARD, MANAGER, LAST_MATCH, MOVIE] {
        assert!(ix.has(p), "missing {p} in background pak");
    }
    drop(ix);

    let r2 = f.call("background:install", vec![Value::Null, Value::Null, json!(0.9), json!(12)]);
    assert_eq!(r2["record"]["generated"]["dim"], json!(0.9));
    assert_eq!(r2["record"]["generated"]["blur"], json!(12));

    f.call("mods:remove", vec![r2["record"]["id"].clone()]);
    assert!(!pak.exists(), "background pak was not removed");
}

#[test]
fn rank_studio_install_writes_pak_and_remove_cleans_it() {
    use crate::rank_look::{LAYOUTS, SCRIPT_COMPILED, STYLES};
    let mut entries = vec![
        entry_at("panorama/scripts/popups/popup_settings.vjs_c", fake_vjs("// template").into()),
        entry_at("scripts/npc/heroes/npc_dota_hero_axe.txt", b"\"HeroID\" \"2\"".to_vec().into()),
    ];
    for (p, _) in STYLES {
        entries.push(entry_at(p, fake_vcss(".Medal {}").into()));
    }
    for p in LAYOUTS {
        entries.push(entry_at(p, fake_vxml("Panel").into()));
    }
    let f = FakeGame::new("rank", &entries);
    // exact shape sent by studio_rank.rs::studio_rank_install
    let look = json!({ "medal": { "tier": 8, "stars": 1, "top": 100 }, "levels": { "axe": 30 }, "every": null });
    let r = f.call("rank:install", vec![look]);
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    for (p, _) in STYLES {
        assert!(ix.has(p), "missing {p} in rank pak");
    }
    assert!(ix.has(SCRIPT_COMPILED), "missing levels script in rank pak");
    assert!(ix.has(LAYOUTS[0]), "missing layout in rank pak");
    drop(ix);

    f.call("mods:remove", vec![r["record"]["id"].clone()]);
    assert!(!pak.exists(), "rank pak was not removed");
}

#[test]
fn arcana_studio_install_writes_pak_and_remove_cleans_it() {
    let set = crate::recolor::recolor_set("razor-crest").unwrap();
    let fx_path = format!("{}test_effect.vpcf_c", set.own[0]);
    let f = FakeGame::new("arcana", &[entry_at(&fx_path, fake_vpcf().into())]);
    // exact shape sent by studio_arcana.rs::arcana_install
    let r = f.call("arcana:install", vec![json!("razor-crest"), json!([60, 120, 255]), json!("recolor")]);
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    assert!(ix.has(&fx_path), "missing recolored effect {fx_path}");
    drop(ix);

    f.call("mods:remove", vec![r["record"]["id"].clone()]);
    assert!(!pak.exists(), "arcana pak was not removed");
}

#[test]
fn cursor_editor_install_writes_files_and_remove_restores_originals() {
    use crate::cursor_files::{ani_from_rgba, bmp_from_rgba, write_res, VSZ};
    let f = FakeGame::new("cursor", &[]);
    let cursor_dir = crate::installer_folder::CURSOR_SUBDIR.iter().fold(f.game.clone(), |p, s| p.join(s));
    std::fs::create_dir_all(&cursor_dir).unwrap();
    let orig_px = vec![9u8; 32 * 32 * 4];
    let orig_ani = ani_from_rgba(&orig_px, 32, (0, 0));
    std::fs::write(cursor_dir.join("cursor_default.ani"), &orig_ani).unwrap();
    for (i, s) in VSZ.iter().enumerate() {
        let px = vec![9u8; (s * s * 4) as usize];
        std::fs::write(cursor_dir.join(format!("cursor_default_vsz{i}.bmp")), bmp_from_rgba(&px, *s, *s)).unwrap();
    }
    std::fs::write(cursor_dir.join("cursor.res"), write_res(&[("cursor_default".into(), (0, 0))].into())).unwrap();

    let own_png = crate::png_paint::encode_rgba(&vec![250u8; 32 * 32 * 4], 32, 32).unwrap();
    let pic_id = crate::safe_zip::sha1_hex(&own_png);
    let mut pngs = serde_json::Map::new();
    for s in VSZ {
        let p = crate::png_paint::encode_rgba(&vec![250u8; (s * s * 4) as usize], s, s).unwrap();
        pngs.insert(s.to_string(), b64(&p));
    }
    // exact shape sent by ed_cursor.rs::cursor_install
    let design = json!({ "states": { "cursor_default": { "from": "own", "picture": pic_id, "hot": [0.25, 0.5] } } });
    let drawn = json!([{ "name": "cursor_default", "hot": [0.25, 0.5], "pngs": pngs }]);
    let pictures = json!([{ "id": pic_id, "png": b64(&own_png) }]);

    let r = f.call("cursor:install", vec![design, drawn, pictures]);
    let installed_ani = std::fs::read(cursor_dir.join("cursor_default.ani")).unwrap();
    assert_ne!(installed_ani, orig_ani, "cursor file was not overwritten");
    let st = f.call("cursor:state", vec![]);
    assert_eq!(st["installed"]["id"], r["record"]["id"]);

    // exact remove call sent by ed_cursor.rs when all cursors revert to game
    f.call("mods:remove", vec![r["record"]["id"].clone()]);
    assert_eq!(std::fs::read(cursor_dir.join("cursor_default.ani")).unwrap(), orig_ani, "original cursor not restored");
}

#[test]
fn portraits_editor_set_writes_pak_and_drop_removes_it() {
    let paths = crate::hero_portrait_service::still_paths("axe");
    let f = FakeGame::new(
        "portraits",
        &[
            entry_at("scripts/npc/heroes/npc_dota_hero_axe.txt", b"\"HeroID\" \"2\"".to_vec().into()),
            entry_at(&paths[0], fake_png_vtex(8, 12).into()),
            entry_at(&paths[1], fake_png_vtex(12, 8).into()),
        ],
    );
    let hero_info = f.call("portraits:hero", vec![json!("axe")]);
    let stills: Vec<Value> = hero_info["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let (w, h) = (t["width"].as_u64().unwrap() as u32, t["height"].as_u64().unwrap() as u32);
            let png = crate::png_strip::encode_png(w, h, &vec![120u8; (w * h * 4) as usize]);
            json!({ "path": t["path"], "png": b64(&png) })
        })
        .collect();
    // exact shape sent by ed_portraits.rs::portraits_install
    let r = f.call("portraits:set", vec![json!("axe"), Value::Array(stills), Value::Null, json!([]), json!("axe.png")]);
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    assert!(ix.has(&paths[0]) && ix.has(&paths[1]), "portrait pak missing expected vtex_c paths");
    drop(ix);

    // taking it off via drop: ["still"], as ed_portraits.rs sends
    let r2 = f.call("portraits:set", vec![json!("axe"), json!([]), Value::Null, json!(["still"]), Value::Null]);
    assert!(r2["record"].is_null());
    assert!(!pak.exists(), "portrait pak was not removed");
}

#[test]
fn icons_editor_set_writes_pak_and_clear_removes_it() {
    let items_game = r#""items_game"
{
    "items"
    {
        "100"
        {
            "name" "Axe Arcana"
            "used_by_heroes"
            {
                "npc_dota_hero_axe" "1"
            }
            "visuals"
            {
                "asset_modifier0"
                {
                    "type" "ability_icon"
                    "asset" "axe_berserkers_call"
                    "modifier" "axe_berserkers_call_arcana"
                }
            }
        }
    }
}
"#;
    let hero_txt = "\"npc_dota_hero_axe\"\n{\n\"Ability1\" \"axe_berserkers_call\"\n}\n";
    let base_icon = crate::ability_icons::icon_file("axe_berserkers_call");
    let alt_icon = crate::ability_icons::icon_file("axe_berserkers_call_arcana");
    let alt_bytes = fake_png_vtex(16, 16);
    let f = FakeGame::new(
        "icons",
        &[
            entry_at("scripts/items/items_game.txt", items_game.as_bytes().to_vec().into()),
            entry_at("scripts/npc/heroes/npc_dota_hero_axe.txt", hero_txt.as_bytes().to_vec().into()),
            entry_at(&base_icon, fake_png_vtex(16, 16).into()),
            entry_at(&alt_icon, alt_bytes.clone().into()),
        ],
    );
    // exact shape sent by ed_icons.rs::icons_pick
    let r = f.call("icons:set", vec![json!("axe"), json!("axe_berserkers_call"), json!("axe_berserkers_call_arcana")]);
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    assert_eq!(ix.read(&base_icon).unwrap().unwrap(), alt_bytes, "ability icon not replaced in pak");
    drop(ix);

    // exact shape sent by ed_icons.rs::icons_clear
    f.call("icons:clear", vec![json!("axe")]);
    assert!(!pak.exists(), "ability icons pak was not removed");
}

#[test]
fn icons_hero_does_not_ask_for_the_decoder_tool() {
    let hero_txt = "\"npc_dota_hero_axe\"\n{\n\"Ability1\" \"axe_berserkers_call\"\n}\n";
    let f = FakeGame::new(
        "icons-vrf",
        &[
            entry_at("scripts/items/items_game.txt", b"\"items_game\" { \"items\" {} }".to_vec().into()),
            entry_at("scripts/npc/heroes/npc_dota_hero_axe.txt", hero_txt.as_bytes().to_vec().into()),
        ],
    );
    let before = f.call("icons:hero", vec![json!("axe")]);
    assert_eq!(before["vrf"], json!(true), "the icons are read by the own decoder: nothing to download");
}

#[test]
fn effects_editor_install_writes_pak_and_remove_cleans_it() {
    let vpcf = "particles/units/heroes/hero_axe/axe_call.vpcf";
    let f = FakeGame::new("fx", &[entry_at(&format!("{vpcf}_c"), fake_vpcf().into())]);
    // exact shape sent by ed_effects.rs::fx_install
    let edits = json!({ "*": { "size": 150, "tint": "#00ff00" } });
    let r = f.call("fx:install", vec![json!(vpcf), edits, json!(false)]);
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    assert!(ix.has(&format!("{vpcf}_c")), "edited vpcf_c missing from pak");
    drop(ix);

    f.call("mods:remove", vec![r["record"]["id"].clone()]);
    assert!(!pak.exists(), "effect pak was not removed");
}

/// Stand-in for `resourcecompiler.exe`: maps each input under `content/dota_addons/` to its compiled
/// `_c` output under `game/dota_addons/`.
#[cfg(windows)]
fn fake_compile_run(
    _exe: &str,
    args: &[String],
    _cwd: Option<&Path>,
    _env: &[(String, String)],
    _timeout_ms: u64,
) -> Result<(i32, String), String> {
    let mut sources: Vec<PathBuf> = Vec::new();
    for w in args.windows(2) {
        if w[0] == "-i" {
            sources.push(PathBuf::from(&w[1]));
        } else if w[0] == "-filelist" {
            let text = std::fs::read_to_string(&w[1]).map_err(|e| e.to_string())?;
            sources.extend(text.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from));
        }
    }
    for src in sources {
        let s = src.to_string_lossy().replace('\\', "/");
        let Some((before, after)) = s.split_once("/content/dota_addons/") else { continue };
        let compiled_rel = if let Some(stem) = after.strip_suffix(".wav").or_else(|| after.strip_suffix(".mp3")) {
            format!("{stem}.vsnd_c")
        } else if let Some(stem) = after.strip_suffix(".vsndevts") {
            format!("{stem}.vsndevts_c")
        } else {
            format!("{after}_c")
        };
        let out = PathBuf::from(before).join("game").join("dota_addons").join(compiled_rel);
        std::fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&out, b"COMPILED").map_err(|e| e.to_string())?;
    }
    Ok((0, String::new()))
}

#[cfg(windows)]
#[test]
fn music_studio_keep_install_and_remove() {
    let ev_path = "soundevents/music/valve_dota_001/soundevents_music.vsndevts_c";
    let kv = crate::kv3::Block::made(kv_obj(vec![(
        "valve_dota_001.music.ui_main",
        kv_obj(vec![
            ("type", kv_str("dota_update_ui_main")),
            ("vsnd_files", kv_arr(vec![kv_str("sounds/music/valve_dota_001/music/ui_main.vsnd")])),
        ]),
    )]));
    let ev_res = crate::resource::made(&[("DATA", crate::kv3::write(&kv).unwrap())]);
    let f = FakeGame::new("music", &[entry_at(ev_path, ev_res.into())]);

    // 1. music:keep with exact GPUI payload
    let wav = fake_wav(2, 4410);
    let kept = f.call("music:keep", vec![b64(&wav)]);
    let id = kept["id"].as_str().unwrap().to_string();

    // 2. music:install with exact GPUI payload from studio_music.rs::install_list
    let songs = vec![json!({ "id": id, "name": "track", "seconds": 1.0, "role": "calm" })];
    let args = vec![Value::Array(songs.clone()), json!(true), json!(true)];
    assert_eq!(check_args("music:install", &args), None);
    let mut run = fake_compile_run;
    let r = crate::owner::owner_music::install(&f.o, &songs, crate::own_music_service::Places { menu: true, game: true }, &mut run);
    assert_eq!(r["ok"], json!(true), "music:install failed: {r}");
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    assert!(ix.has(&format!("{}_c", crate::own_music::song_path(&id))), "compiled song missing");
    assert!(ix.has(ev_path), "patched music events missing");
    drop(ix);

    // 3. empty song list removes the music pak
    let off = crate::owner::owner_music::install(&f.o, &[], crate::own_music_service::Places { menu: true, game: true }, &mut run);
    assert_eq!(off["ok"], json!(true));
    assert!(off["record"].is_null());
    assert!(!pak.exists(), "music pak was not removed");
}

#[cfg(windows)]
#[test]
fn sounds_editor_add_and_remove() {
    let ev_path = "soundevents/game_sounds_heroes/game_sounds_axe.vsndevts_c";
    let kv = crate::kv3::Block::made(kv_obj(vec![(
        "Hero_Axe.Berserkers_Call",
        kv_obj(vec![
            ("type", kv_str("dota_src1_3d")),
            ("vsnd_files", kv_arr(vec![kv_str("sounds/weapons/hero/axe/berserkers_call.vsnd")])),
        ]),
    )]));
    let ev_res = crate::resource::made(&[("DATA", crate::kv3::write(&kv).unwrap())]);
    let f = FakeGame::new("sounds", &[entry_at(ev_path, ev_res.into())]);

    // exact shape sent by ed_sounds.rs::sounds_install
    let add_args = vec![
        json!("axe"),
        json!("Hero_Axe.Berserkers_Call"),
        json!("replace"),
        json!(1.0),
        b64(&fake_wav(1, 2205)),
        json!("call.wav"),
    ];
    assert_eq!(check_args("sounds:add", &add_args), None);
    let mut run = fake_compile_run;
    let r = crate::owner::owner_tools::sounds_add(&f.o, &add_args, &mut run);
    assert_eq!(r["ok"], json!(true), "sounds:add failed: {r}");
    let pak = f.pak_path(&r["record"]);
    assert!(pak.exists());
    let ix = Index::open(&pak).unwrap();
    assert!(ix.has("sounds/weapons/hero/axe/berserkers_call.vsnd_c"), "compiled replacement sound missing");
    drop(ix);

    // exact shape sent by ed_sounds.rs::sounds_remove
    let rm_args = vec![json!("axe"), json!("Hero_Axe.Berserkers_Call")];
    assert_eq!(check_args("sounds:remove", &rm_args), None);
    let r2 = crate::owner::owner_tools::sounds_remove(&f.o, &rm_args, &mut run);
    assert_eq!(r2["ok"], json!(true), "sounds:remove failed: {r2}");
    assert!(r2["record"].is_null());
    assert!(!pak.exists(), "sounds pak was not removed");
}

#[test]
fn item_icons_take_a_picture_or_another_items_icon_and_give_the_games_back() {
    use crate::item_icons::icon_file;
    let script = "\"DOTAAbilities\"\n{\n\t\"item_blink\"\n\t{\n\t}\n\t\"item_desolator\"\n\t{\n\t}\n}\n";
    let words = "\"lang\"\n{\n\"Tokens\"\n{\n\"DOTA_Tooltip_Ability_item_blink\" \"Blink Dagger\"\n\"DOTA_Tooltip_Ability_item_desolator\" \"Desolator\"\n}\n}\n";
    let deso = fake_png_vtex(88, 64);
    let f = FakeGame::new(
        "item-icons",
        &[
            entry_at("scripts/npc/items.txt", script.as_bytes().to_vec().into()),
            entry_at("resource/localization/abilities_english.txt", words.as_bytes().to_vec().into()),
            entry_at(&icon_file("blink"), b"compressed".to_vec().into()),
            entry_at(&icon_file("desolator"), deso.clone().into()),
        ],
    );
    let state = f.call("itemicons:state", vec![]);
    assert_eq!(state["size"], json!([88, 64]));
    assert_eq!(state["items"][0], json!({ "item": "blink", "name": "Blink Dagger" }));

    // another item's icon, as ed_item_icons.rs sends it
    let r = f.call("itemicons:set", vec![json!("blink"), json!("item:desolator")]);
    let pak = f.pak_path(&r["record"]);
    assert_eq!(Index::open(&pak).unwrap().read(&icon_file("blink")).unwrap().unwrap(), deso);

    // a picture of the wrong size is refused, one of the right size goes in
    let png = |w: u32, h: u32| b64(&crate::png_strip::encode_png(w, h, &vec![90u8; (w * h * 4) as usize]));
    let bad = f.o.invoke("itemicons:set", &[json!("blink"), json!("own"), png(10, 10)]).unwrap().unwrap();
    assert!(bad["error"].is_string(), "{bad}");
    let r = f.call("itemicons:set", vec![json!("blink"), json!("own"), png(88, 64)]);
    let file = Index::open(&f.pak_path(&r["record"])).unwrap().read(&icon_file("blink")).unwrap().unwrap();
    assert_eq!(crate::png_strip::decode_png(crate::vtex::png_from_vtex(&file).unwrap()).unwrap().width, 88);
    let state = f.call("itemicons:state", vec![]);
    assert_eq!(state["own"].as_object().unwrap().len(), 1);

    // built again after an update of the game, switched off as the player left it
    let id = crate::js::string(&r["record"]["id"]);
    f.call("mods:setEnabled", vec![json!(id), json!(false)]);
    let mut c = f.o.core();
    assert_eq!(crate::item_icons::ItemIcons::due(&c.library, std::slice::from_ref(&id)), Some(id.clone()));
    let svc = crate::item_icons::ItemIcons::new(&c.user_data, c.game());
    let crate::owner::Core { installer, library, .. } = &mut *c;
    assert!(svc.rebuild(installer, library, &mut |_| {}));
    assert_eq!(library.list().iter().find(|r| r["id"] == json!(id)).unwrap()["enabled"], json!(false));
    drop(c);

    let r = f.call("itemicons:set", vec![json!("blink"), Value::Null]);
    assert!(r["record"].is_null());
    assert!(f.call("itemicons:state", vec![])["picks"].as_object().unwrap().is_empty());
}

#[test]
fn ability_texts_go_in_and_the_games_come_back() {
    let table = "\"lang\"\n{\n\"Language\" \"english\"\n\"Tokens\"\n{\n\
        \"DOTA_Tooltip_ability_axe_call\" \"Berserker's Call\"\n\
        \"DOTA_Tooltip_ability_axe_call_Description\" \"Taunts for %duration% seconds.\"\n\
        \"DOTA_Tooltip_ability_axe_call_duration\" \"DURATION:\"\n}\n}\n";
    let file = crate::ability_texts::table_file("english");
    let game_with = |table: &str| {
        [
            entry_at("panorama/images/heroes/selection/npc_dota_hero_axe_png.vtex_c", b"x".to_vec().into()),
            entry_at("scripts/npc/heroes/npc_dota_hero_axe.txt", b"\"Ability1\"\t\"axe_call\"\n".to_vec().into()),
            entry_at(&file, table.as_bytes().to_vec().into()),
        ]
    };
    let f = FakeGame::new("ability-texts", &game_with(table));
    assert_eq!(f.call("abilitytexts:heroes", vec![])["heroes"][0]["changed"], json!(false));
    let state = f.call("abilitytexts:hero", vec![json!("axe")]);
    let texts = state["abilities"][0]["texts"].as_array().unwrap();
    assert_eq!(texts.len(), 2, "the label of a number is not offered: {state}");
    assert_eq!(texts[1]["numbers"], json!(["%duration%"]));

    // the fields that changed, as ed_ability_texts.rs sends them
    let token = texts[1]["token"].clone();
    let typed = "He shouts \"come here\"\nfor %duration% s.";
    let r = f.call("abilitytexts:set", vec![json!("axe"), json!([{ "token": token, "text": typed }])]);
    let pak = f.pak_path(&r["record"]);
    let out = Index::open(&pak).unwrap().read(&file).unwrap().unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains(r#"He shouts \"come here\"\nfor %duration% s."#) && out.contains("DURATION:"), "{out}");
    let state = f.call("abilitytexts:hero", vec![json!("axe")]);
    assert_eq!(state["abilities"][0]["texts"][1]["own"], json!(typed));
    assert_eq!(state["abilities"][0]["texts"][1]["game"], json!("Taunts for %duration% seconds."));
    assert_eq!(f.call("abilitytexts:heroes", vec![])["heroes"][0]["changed"], json!(true));

    // a patch rewords the ability and brings another: the repair the patch watch starts builds the
    // pak again by itself, with the game's new lines and the player's own still in place
    let patched = table
        .replace("Taunts for", "Now taunts and slows for")
        .replace("\"DURATION:\"", "\"LASTS:\"\n\"DOTA_Tooltip_ability_axe_new\" \"New one\"");
    std::fs::write(f.game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&game_with(&patched))).unwrap();
    crate::owner_game::repair_after_patch(&f.o, json!("patch"));
    f.o.settled();
    let rec = f.o.core().library.list()[0].clone();
    let out = Index::open(&f.pak_path(&rec)).unwrap().read(&file).unwrap().unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.contains("LASTS:") && out.contains("New one") && !out.contains("DURATION:"),
        "the old table stayed: {out}"
    );
    assert!(out.contains(r#"He shouts \"come here\"\nfor %duration% s."#), "the player's text went: {out}");
    let state = f.call("abilitytexts:hero", vec![json!("axe")]);
    assert_eq!(state["abilities"][0]["texts"][1]["game"], json!("Now taunts and slows for %duration% seconds."));

    // built again after an update of the game, switched off as the player left it
    let id = crate::js::string(&r["record"]["id"]);
    f.call("mods:setEnabled", vec![json!(id), json!(false)]);
    {
        let mut c = f.o.core();
        assert!(crate::ability_texts::AbilityTexts::due(&c.library, std::slice::from_ref(&id)).is_some());
        let svc = crate::ability_texts::AbilityTexts::new(c.game());
        let crate::owner::Core { installer, library, .. } = &mut *c;
        assert!(svc.rebuild(installer, library, &mut |_| {}));
        assert_eq!(library.list()[0]["enabled"], json!(false));
    }

    let r = f.call("abilitytexts:set", vec![json!("axe"), json!([{ "token": token, "text": null }])]);
    assert!(r["record"].is_null());
    assert!(!pak.exists(), "the pak was not removed");
}

#[test]
fn own_font_goes_over_the_games_and_comes_off() {
    use crate::font_file::{FontFile, tests::made};
    let f = FakeGame::new("own-font", &[]);
    let dir = f.game.join("dota").join("panorama").join("fonts");
    std::fs::create_dir_all(&dir).unwrap();
    let theirs = made(1000, 400, "Radiance", 'A', &[]);
    let file = dir.join("radiance-regular.otf");
    std::fs::write(&file, &theirs).unwrap();
    assert!(f.call("font:state", vec![])["parts"]["text"].is_null());

    // the picked file, as ed_font.rs sends it
    let mine = made(2048, 400, "Mine", 'Ж', &[]);
    f.call("font:set", vec![json!("text"), json!("mine.ttf"), b64(&mine)]);
    let on = FontFile::read(&std::fs::read(&file).unwrap()).unwrap();
    assert!(on.has('Ж') && on.family().as_deref() == Some("Radiance"));
    let state = f.call("font:state", vec![]);
    assert_eq!(state["parts"]["text"]["family"], json!("Mine"));
    assert_eq!(state["parts"]["text"]["font"], b64(&mine));

    let r = f.call("font:set", vec![json!("text"), Value::Null, Value::Null]);
    assert!(r["record"].is_null());
    assert_eq!(std::fs::read(&file).unwrap(), theirs);
}

#[test]
fn a_font_and_a_cursor_zip_go_in_by_import_and_come_off() {
    use crate::font_file::{FontFile, tests::made};
    let f = FakeGame::new("loose-import", &[]);
    let fonts = f.game.join("dota").join("panorama").join("fonts");
    let cursor = crate::installer_folder::CURSOR_SUBDIR.iter().fold(f.game.clone(), |p, s| p.join(s));
    std::fs::create_dir_all(&fonts).unwrap();
    std::fs::create_dir_all(&cursor).unwrap();
    let (font, bmp) = (fonts.join("radiance-regular.otf"), cursor.join("cursor_buy.bmp"));
    let theirs = made(1000, 400, "Radiance", 'A', &[]);
    std::fs::write(&font, &theirs).unwrap();
    std::fs::write(&bmp, b"valve").unwrap();
    let zip = |name: &str, entries: &[(&str, Vec<u8>)]| {
        let entries: Vec<_> = entries.iter().map(|(n, b)| (n.to_string(), b.clone())).collect();
        let path = f.game.parent().unwrap().join(name);
        std::fs::write(&path, crate::safe_zip::write_zip(&entries).unwrap()).unwrap();
        path
    };
    let mine = made(1000, 400, "Radiance", 'Ж', &[]);
    let set = zip("Tape.zip", &[("Tape/assets/custom/radiance-regular.otf", mine)]);
    let demon = zip("Demon.zip", &[("Demon/cursor/cursor_buy.bmp", b"mine".to_vec())]);
    // a program beside the pictures: no cursor set
    let odd = zip("Odd.zip", &[("Odd/cursor/cursor_buy.bmp", b"x".to_vec()), ("Odd/cursor/run.exe", b"x".to_vec())]);
    assert_eq!(crate::import::loose_kind(&odd), None);

    let r = f.call("mods:importPaths", vec![json!([set, demon])]);
    assert_eq!(r["imported"].as_array().map(Vec::len), Some(2), "{r}");
    assert!(FontFile::read(&std::fs::read(&font).unwrap()).unwrap().has('Ж'));
    assert_eq!(std::fs::read(&bmp).unwrap(), b"mine");
    let ids: Vec<Value> = f.o.core().library.list().iter().map(|m| m["id"].clone()).collect();
    for id in ids {
        f.call("mods:remove", vec![id]);
    }
    assert_eq!(std::fs::read(&font).unwrap(), theirs);
    assert_eq!(std::fs::read(&bmp).unwrap(), b"valve");
}
