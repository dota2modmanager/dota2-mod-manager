//! The hero demo scenario (and `--towers`) for dota-bench.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use mm_core::js;
use serde_json::{json, Value};

use super::env::{format_opt_f64, log_since, write_json};
use super::guard::{sleep_checked, until};
use super::hear;
use super::runner::{Session, H, HERO, W};
use super::scene::{self, Bar};
use super::verdict::attack_verdict;
use crate::game::{read_file, resolve};

// The demo panel, ability bar and fight crop, measured in 1600x900 and scaled to 1920x1080.
const LEVEL30: [i32; 2] = [204, 324];
const SCEPTER: [i32; 2] = [140, 364];
const SHARD: [i32; 2] = [232, 364];
const DUMMY: [i32; 2] = [227, 256];
const ENEMY: [i32; 2] = [140, 256];
const MANA: [i32; 2] = [22, 472];
const REFRESH: [i32; 2] = [151, 535];
const DECLINE: [i32; 2] = [1090, 676];
const TOWERS: [i32; 2] = [18, 500];
const TOWER_GOOD: [i32; 2] = [118, 983];
const TOWER_BAD: [i32; 2] = [202, 928];
const ICONS: [i32; 4] = [700, 925, 560, 115];
const FIGHT: [i32; 4] = [756, 240, 348, 372];

impl Session<'_> {
    pub fn run_demo(&mut self) -> Result<Option<usize>, String> {
        let cam = self.cfg.cam;
        let mut launch = vec![
            "-applaunch".into(),
            "570".into(),
            "-windowed".into(),
            "-noborder".into(),
            "-w".into(),
            W.to_string(),
            "-h".into(),
            H.to_string(),
        ];
        if let Some(m) = &self.cfg.map {
            let val = match m.as_str() {
                "small" => "0",
                "full" => "1",
                other => other,
            };
            launch.push("+dota_hero_demo_map".into());
            launch.push(val.into());
        }
        launch.extend([
            "+dota_demo_hero".into(),
            format!("npc_dota_hero_{}", self.cfg.hero),
            "+dota_camera_distance".into(),
            self.cfg.camera.clone(),
        ]);
        let started = self.launch_dota(&launch)?;
        let log = self.cfg.log.clone();
        until(
            || log_since(&log, started).contains("OnAddNewHeroEntry"),
            240_000,
            "the demo to start",
        )?;
        sleep_checked(4000)?;

        let centre = (HERO[0] + HERO[2] / 2, HERO[1] + HERO[3] / 3);
        let mut bars = self.shot("01-idle", Some([centre.0, centre.1 + 80]))?;
        let mut hero_bar = scene::follow(&bars, centre, "green", &[]);
        // a party invite from another player can cover the screen: declined, as the player allowed
        for _ in 0..3 {
            if hero_bar.is_some() {
                break;
            }
            self.note("no health bar: declining a party invite, in case that is what covers it")?;
            self.click(DECLINE)?;
            sleep_checked(1500)?;
            bars = self.shot("01-idle", Some([centre.0, centre.1 + 80]))?;
            hero_bar = scene::follow(&bars, centre, "green", &[]);
        }
        let mut hero_bar = hero_bar.ok_or("bench: the hero's health bar is not on screen")?;

        if self.cfg.towers {
            self.run_towers()?;
            return Ok(None);
        }

        let close = [W / 2 - 400, H / 2 - 330, 800, 660];
        let turn = format!("{},{},{},{}", W / 2 + 200, H / 2, W / 2 - 250, H / 2);

        if self.cfg.idle_seconds > 0.0 {
            let step = js::round(70.0 * 700.0 / cam) as i32;
            let by = hero_bar.y + js::round(110.0 * 700.0 / cam) as i32 + step;
            self.rclick([hero_bar.x, by])?;
            sleep_checked(1200)?;
            let shifted = Bar {
                y: hero_bar.y + step,
                ..hero_bar.clone()
            };
            self.click(scene::body_of(&shifted, cam))?;
            sleep_checked(300)?;
            self.key(&self.cfg.inspect_key)?;
            sleep_checked(1500)?;
            self.burst(
                "01-idle-long",
                close,
                js::round(self.cfg.idle_seconds * 4.0) as usize,
                250,
                0.5,
            )?;
            self.key(&self.cfg.inspect_key)?;
            sleep_checked(2000)?;
            bars = self.shot("01-idle-after", None)?;
            hero_bar =
                scene::follow(&bars, (hero_bar.x, hero_bar.y), "green", &[]).unwrap_or(hero_bar);
        }

        if self.cfg.death {
            self.command(&["host_timescale 0.25"])?;
            let kill_cmd = format!("dota_kill_unit_by_name npc_dota_hero_{}", self.cfg.hero);
            self.command(&[&kill_cmd])?;
            let r = js::round(240.0 * 700.0 / cam) as i32;
            let rect = [
                hero_bar.x - r,
                hero_bar.y - js::round(f64::from(r) * 0.8) as i32,
                2 * r,
                2 * r,
            ];
            self.burst("01-death", rect, 24, 300, 0.5)?;
            self.command(&["host_timescale 1"])?;
            sleep_checked(6000)?;
            bars = self.shot("01-death-after", None)?;
            hero_bar =
                scene::follow(&bars, (hero_bar.x, hero_bar.y), "green", &[]).unwrap_or(hero_bar);
        }

        if self.cfg.spawn {
            let kill_cmd = format!("dota_kill_unit_by_name npc_dota_hero_{}", self.cfg.hero);
            self.command(&[&kill_cmd])?;
            let r = js::round(240.0 * 700.0 / cam) as i32;
            let rect = [
                hero_bar.x - r,
                hero_bar.y - js::round(f64::from(r) * 0.6) as i32,
                2 * r,
                js::round(f64::from(r) * 2.2) as i32,
            ];
            self.burst("01-spawn", rect, 40, 150, 0.5)?;
            bars = self.shot("01-spawn-after", None)?;
            hero_bar =
                scene::follow(&bars, (hero_bar.x, hero_bar.y), "green", &[]).unwrap_or(hero_bar);
        }

        for (name, at) in [("level30", LEVEL30), ("scepter", SCEPTER), ("shard", SHARD)] {
            self.click(at)?;
            sleep_checked(1800)?;
            self.shot(&format!("02-{name}"), Some(scene::body_of(&hero_bar, cam)))?;
        }
        self.click(MANA)?;
        sleep_checked(1500)?;
        let wtf = self.command(&["dota_ability_debug_enable"])?;
        let full = self.cfg.out_dir.join("02-abilities.png");
        let full_s = full.to_string_lossy().into_owned();
        self.ps("shot.ps1", &["-Out".into(), full_s.clone()])?;
        let crop_args: Vec<String> = [
            "-In",
            &full_s,
            "-Out",
            &self.cfg.out_dir.join("02-icons.png").to_string_lossy(),
            "-X",
            &ICONS[0].to_string(),
            "-Y",
            &ICONS[1].to_string(),
            "-W",
            &ICONS[2].to_string(),
            "-H",
            &ICONS[3].to_string(),
            "-Scale",
            "2",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        self.ps("crop.ps1", &crop_args)?;
        let _ = fs::remove_file(&full);
        self.shots.push("02-icons".into());

        // the hero close, from in front and round it: the in-world inspect, turned by dragging
        self.click(scene::body_of(&hero_bar, cam))?;
        sleep_checked(500)?;
        self.key(&self.cfg.inspect_key)?;
        sleep_checked(2000)?;
        self.shot("03-inspect-0", None)?;
        self.burst("03-inspect-idle", close, 8, 250, 0.5)?;
        for k in 1..=3 {
            self.drag(&turn, "left")?;
            sleep_checked(900)?;
            self.shot(&format!("03-inspect-{k}"), None)?;
        }
        self.key(&self.cfg.inspect_key)?;
        sleep_checked(2000)?;
        bars = self.shot("04-back", None)?;
        hero_bar = scene::follow(&bars, (hero_bar.x, hero_bar.y), "green", &[]).unwrap_or(hero_bar);

        let before = bars;
        self.click(DUMMY)?;
        sleep_checked(2000)?;
        bars = self.shot("04-dummy", None)?;
        let mut dummy = scene::spawned(&before, &bars, "red")
            .ok_or("bench: the dummy's bar did not show up")?;
        let away = [
            hero_bar.x - js::round(320.0 * 700.0 / cam) as i32,
            hero_bar.y + js::round(150.0 * 700.0 / cam) as i32,
        ];
        self.rclick(away)?;
        sleep_checked(3000)?;

        for (idx, (dx, dy)) in [(0, 1), (1, 0), (0, -1), (-1, 0)].into_iter().enumerate() {
            let to = [away[0] + dx * 70, away[1] + dy * 70];
            self.rclick(to)?;
            sleep_checked(1300)?;
            self.shot(
                &format!("05-turn-{}", idx + 1),
                Some([to[0], to[1] - js::round(90.0 * 700.0 / cam) as i32]),
            )?;
        }

        let far = js::round(520.0 * 700.0 / cam) as i32;
        let lane = [
            away[0] - js::round(120.0 * 700.0 / cam) as i32,
            away[1] - js::round(300.0 * 700.0 / cam) as i32,
            far + js::round(240.0 * 700.0 / cam) as i32,
            js::round(360.0 * 700.0 / cam) as i32,
        ];
        self.rclick([away[0] + far, away[1]])?;
        self.burst("05-walk-right", lane, 10, 200, 0.5)?;
        self.rclick(away)?;
        self.burst("05-walk-left", lane, 10, 200, 0.5)?;
        sleep_checked(500)?;

        bars = self.shot("05-before-enemy", None)?;
        self.click(ENEMY)?;
        sleep_checked(2500)?;
        let mut with_enemy = self.shot("05-enemy", None)?;
        let mut enemy = scene::spawned(&bars, &with_enemy, "red");
        if enemy.is_none() {
            self.note("the enemy hero's bar did not show up; aimed abilities go to the dummy")?;
        }
        self.rclick([
            away[0] + js::round(60.0 * 700.0 / cam) as i32,
            away[1] + js::round(200.0 * 700.0 / cam) as i32,
        ])?;
        sleep_checked(2500)?;
        with_enemy = self.shot("05-apart", None)?;
        enemy = enemy.and_then(|e| scene::follow(&with_enemy, (e.x, e.y), "red", &[&dummy]));
        let skip_enemy: Vec<&Bar> = enemy.iter().collect();
        dummy = scene::follow(&with_enemy, (dummy.x, dummy.y), "red", &skip_enemy).unwrap_or(dummy);
        hero_bar =
            scene::follow(&with_enemy, (hero_bar.x, hero_bar.y), "green", &[]).unwrap_or(hero_bar);

        self.rclick(scene::body_of(&dummy, cam))?;
        sleep_checked(2500)?;
        bars = self.shot("06-attack", Some(scene::body_of(&hero_bar, cam)))?;
        hero_bar = scene::follow(&bars, (hero_bar.x, hero_bar.y), "green", &[]).unwrap_or(hero_bar);
        let [hx, hy] = scene::body_of(&hero_bar, cam);
        let diffs = self.burst(
            "06-swing",
            scene::frame(&[[hx, hy - 40]], 0, [FIGHT[2], FIGHT[3]], [W, H]),
            16,
            80,
            0.6,
        )?;
        let verdict = attack_verdict(&diffs);
        let verdict_path = self.cfg.out_dir.join("verdict.json");
        write_json(
            &verdict_path,
            &json!({
                "vpk": self.cfg.vpk, "hero": self.cfg.hero,
                "median": verdict.median, "swings": verdict.swings,
                "diffs": diffs, "notes": self.notes,
            }),
        )?;
        let label = match verdict.swings {
            Some(true) => "swings",
            Some(false) => "DOES NOT SWING",
            None => "could not be judged",
        };
        self.say(&format!(
            "bench: the attack {label} (median change {})",
            format_opt_f64(verdict.median)
        ))?;

        self.key(&self.cfg.inspect_key)?;
        sleep_checked(1800)?;
        self.burst("06-attack-close", close, 12, 120, 0.5)?;
        self.drag(&turn, "left")?;
        sleep_checked(700)?;
        self.burst("06-attack-close-side", close, 12, 120, 0.5)?;
        self.key(&self.cfg.inspect_key)?;
        sleep_checked(2000)?;

        if self.cfg.sound.is_some() && self.cfg.short {
            self.note("--sound is heard while the abilities are cast, which --short leaves out")?;
        }
        if !self.cfg.short {
            self.cast_skills(&mut hero_bar, &dummy, &mut enemy, wtf, &verdict_path)?;
        }
        self.shot("08-end", None)?;
        Ok(Some(self.shots.len()))
    }

    fn cast_skills(
        &mut self,
        hero_bar: &mut Bar,
        dummy: &Bar,
        enemy: &mut Option<Bar>,
        wtf: bool,
        verdict_path: &Path,
    ) -> Result<(), String> {
        let cam = self.cfg.cam;
        let heard = self.cfg.out_dir.join("heard.wav");
        let stop = self.cfg.out_dir.join("heard.stop");
        let _ = fs::remove_file(&stop);
        if self.cfg.sound.is_some() {
            let child = Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(self.cfg.ps_dir.join("record.ps1"))
                .args([
                    "-Out",
                    &heard.to_string_lossy(),
                    "-Seconds",
                    "600",
                    "-Stop",
                    &stop.to_string_lossy(),
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("bench: record.ps1 failed to start: {e}"))?;
            self.guard.set_recorder(stop.clone(), child);
        }
        for skill in &self.cfg.skills {
            let look = self
                .cfg
                .out_dir
                .join(format!("07-before-{}.png", skill.key));
            let look_s = look.to_string_lossy().into_owned();
            self.ps("shot.ps1", &["-Out".into(), look_s.clone()])?;
            let bars = scene::read_bars(&self.ps("bars.ps1", &["-In".into(), look_s])?);
            let _ = fs::remove_file(&look);
            if let Some(h) = scene::follow(&bars, (hero_bar.x, hero_bar.y), "green", &[]) {
                *hero_bar = h;
            }
            let target = if skill.enemy {
                enemy
                    .as_ref()
                    .and_then(|e| scene::follow(&bars, (e.x, e.y), "red", &[dummy]))
                    .or_else(|| scene::follow(&bars, (dummy.x, dummy.y), "red", &[]))
            } else {
                None
            };
            if skill.enemy && enemy.is_some() {
                if let Some(t) = &target {
                    *enemy = Some(t.clone());
                }
            }
            if !wtf {
                self.click(REFRESH)?;
                sleep_checked(600)?;
            }
            if let Some(t) = &target {
                self.hover(scene::body_of(t, cam))?;
            }
            sleep_checked(200)?;
            self.key(&skill.key)?;
            sleep_checked(150)?;
            if let Some(t) = &target {
                self.click(scene::body_of(t, cam))?;
            } else if skill.enemy {
                self.note(format!("{}: no enemy on screen to aim at", skill.key))?;
            }
            let mut points = vec![scene::body_of(hero_bar, cam)];
            if let Some(t) = &target {
                points.push(scene::body_of(t, cam));
            }
            self.burst(
                &format!("07-skill-{}", skill.key),
                scene::frame(&points, 260, [900, 640], [W, H]),
                12,
                220,
                0.45,
            )?;
            self.shot(
                &format!("07-skill-{}-after", skill.key),
                Some(scene::body_of(hero_bar, cam)),
            )?;
            self.click(scene::body_of(hero_bar, cam))?;
            sleep_checked(1500)?;
        }
        if let Some(mut rec) = self.guard.take_recorder() {
            let _ = fs::write(&rec.stop_file, b"");
            let _ = rec.child.wait();
            let sound_path = self.cfg.sound.as_deref().unwrap_or("");
            let (result_json, heard_flag, score, at) = if heard.exists() {
                let r = hear::hear(Path::new(&resolve(sound_path)), &heard)?;
                (r.to_json(), r.heard, r.score, r.at)
            } else {
                (
                    json!({ "heard": false, "score": 0, "at": 0, "error": "nothing was recorded" }),
                    false,
                    0.0,
                    0.0,
                )
            };
            let mut doc: Value = serde_json::from_slice(&read_file(verdict_path)?)
                .map_err(|e| format!("{}: {e}", verdict_path.display()))?;
            doc["sound"] = result_json;
            write_json(verdict_path, &doc)?;
            let said = if heard_flag {
                "was heard"
            } else {
                "WAS NOT HEARD"
            };
            self.say(&format!(
                "bench: the sound {said} (match {score} at {at} s of the casts)"
            ))?;
        }
        Ok(())
    }

    fn run_towers(&mut self) -> Result<(), String> {
        let box_path = self.cfg.out_dir.join("box.png");
        let box_s = box_path.to_string_lossy().into_owned();
        self.ps("shot.ps1", &["-Out".into(), box_s.clone()])?;
        let rgb_out = self.ps(
            "pixel.ps1",
            &[
                "-In".into(),
                box_s,
                "-X".into(),
                (TOWERS[0] + 4).to_string(),
                "-Y".into(),
                TOWERS[1].to_string(),
            ],
        )?;
        let _ = fs::remove_file(&box_path);
        let sum: i32 = rgb_out
            .split_whitespace()
            .take(3)
            .filter_map(|n| n.parse::<i32>().ok())
            .sum();
        if sum < 300 {
            self.click(TOWERS)?;
            sleep_checked(3000)?;
        }
        self.command(&["dota_all_vision 1"])?;
        sleep_checked(1000)?;
        let names: Vec<String> = self
            .cfg
            .units
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        let default_looks = format!(
            "{},{};{},{}",
            TOWER_GOOD[0], TOWER_GOOD[1], TOWER_BAD[0], TOWER_BAD[1]
        );
        let looks: Vec<String> = self
            .cfg
            .look
            .as_deref()
            .unwrap_or(&default_looks)
            .split(';')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        for (k, at) in looks.iter().enumerate() {
            let coords: Vec<i32> = at
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            if coords.len() < 2 {
                return Err(format!("bench: invalid --look coordinate \"{at}\""));
            }
            self.click([coords[0], coords[1]])?;
            sleep_checked(1500)?;
            self.shot(&format!("10-tower-{}", k + 1), None)?;
            if let Some(unit) = names.get(k) {
                let kill_cmd = format!("dota_kill_unit_by_name {unit}");
                self.command(&[&kill_cmd])?;
                self.burst(
                    &format!("10-tower-{}-falls", k + 1),
                    [W / 2 - 600, H / 2 - 450, 1200, 900],
                    16,
                    300,
                    0.4,
                )?;
            }
        }
        let verdict = json!({ "vpk": self.cfg.vpk, "towers": looks.len(), "notes": self.notes });
        write_json(&self.cfg.out_dir.join("verdict.json"), &verdict)
    }
}
