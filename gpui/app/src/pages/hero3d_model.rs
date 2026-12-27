//! What decides things in the hero's 3D view, apart from the drawing: the camera that orbits the
//! hero, the motion list's words (motion-label.ts,
//! stage-tools.tsx) and how often a frame is asked for (game-view.ts).

use std::time::{Duration, Instant};

use crate::smooth_scroll::NOTCH_PX;

pub type Point = [f32; 3];

const RADIANS: f32 = std::f32::consts::PI / 180.;
/// camera.ts TILT: how far the camera climbs the arc, in radians.
pub const TILT: (f32, f32) = (-0.2, 1.35);
/// The distance as a share of the framed one.
pub const ZOOM: (f32, f32) = (0.3, 1.2);
/// game-view.ts LARGEST: the longest side of a frame, in pixels.
pub const LARGEST: f32 = 1600.;
/// How often the window asks for a frame: 60 a second.
pub const BEAT: Duration = Duration::from_micros(16_667);
/// A drag turns the hero by half a degree a pixel, as in the game (`sf_loadout_rotate_grab_scale`).
pub const TURN_PER_PX: f32 = 0.5 * std::f32::consts::PI / 180.;
/// How much of the way to where the hand turned him he goes in a second, as in the game
/// (`sf_loadout_rotate_frametime_multiplier`).
const FOLLOW: f32 = 8.;
/// How much the camera climbs a pixel, on a stage where it does (`Orbit::free`).
pub const TILT_PER_PX: f32 = 0.006;
/// How many times farther one notch of the wheel puts the camera.
const ZOOM_PER_NOTCH: f32 = 1.12;

pub fn clamp_tilt(tilt: f32) -> f32 {
    tilt.clamp(TILT.0, TILT.1)
}

/// The zoom after the wheel has gone `dy` pixels. Each notch is the same share of what is left, and
/// a part of a notch its part of that: smooth_scroll.rs hands a notch over in many small steps.
pub fn step_zoom(zoom: f32, dy: f32) -> f32 {
    (zoom * ZOOM_PER_NOTCH.powf(dy / NOTCH_PX)).clamp(ZOOM.0, ZOOM.1)
}

/// The camera the game gives a hero, as the orbit around him starts.
#[derive(Clone, Debug, PartialEq)]
pub struct GameCamera {
    pub position: Point,
    pub angles: Point,
    pub fov: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    tilt: f32,
    zoom: f32,
    /// how much higher than the page's own middle it looks
    lift: f32,
}

/// The game's x toward the player, y to the right, z up.
///
/// A hero is seen as on the game's own page: the camera stands where the game puts it and the hand
/// turns only him. From elsewhere the page falls apart: its backdrop is a picture, the pedestal ends
/// under him, and the lamps are in sight. A model of the world or an effect has no page to be like,
/// so the camera climbs around those and comes closer.
#[derive(Clone, Debug)]
pub struct Orbit {
    camera: GameCamera,
    target: Point,
    free: bool,
    distance: f32,
    view: (f32, f32),
    home: Pose,
    now: Pose,
}

impl Orbit {
    pub fn new(camera: GameCamera) -> Orbit {
        // the game writes a look slightly up as 358 degrees
        let pitch = (((camera.angles[0] + 180.) % 360. + 360.) % 360. - 180.) * RADIANS;
        let yaw = camera.angles[1] * RADIANS;
        let look = [pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), -pitch.sin()];
        let [px, py, pz] = camera.position;
        let flat = (look[0] * look[0] + look[1] * look[1]).max(1e-6);
        let distance = (-(px * look[0] + py * look[1]) / flat).max(1.);
        let target = [px + look[0] * distance, py + look[1] * distance, pz + look[2] * distance];
        let home = Pose { tilt: pitch, zoom: 1., lift: 0. };
        Orbit { camera, target, free: false, distance, view: (-yaw.cos(), -yaw.sin()), home, now: home }
    }

    /// For a stage with no page of the game's to be like: the camera moves, and stands farther back
    /// where the stage is narrower than `wide` heights, so that all that is on it stays in sight.
    pub fn free(mut self, wide: f32, width: f32, height: f32) -> Orbit {
        self.free = true;
        self.fitted(wide, 0., width, height)
    }

    /// The camera stays still, but stands as far back as a narrow stage asks: a creature on its
    /// hero's page. What it stands on stays `low` halves of the height below the middle.
    pub fn fitted(mut self, wide: f32, low: f32, width: f32, height: f32) -> Orbit {
        if width > 0. && height > 0. {
            let back = self.distance * ((wide / (width / height)).max(1.) - 1.);
            self.distance += back;
            self.target[2] += low * (self.camera.fov * RADIANS / 2.).tan() * back / self.now.tilt.cos().powi(2);
        }
        self
    }

    /// The camera let go on a hero's own page, or put back in its place there.
    pub fn look_around(&mut self, on: bool) {
        self.free = on;
        if !on {
            self.reset();
        }
    }

    /// Whether the camera moves at all.
    pub fn is_free(&self) -> bool {
        self.free
    }

    pub fn tilt(&mut self, by: f32) {
        if self.free {
            self.now.tilt = clamp_tilt(self.now.tilt + by);
        }
    }

    /// `up`: how far over the middle of the stage the pointer is, in halves of its height. What is
    /// at that height stays there, so the wheel comes closer to the face it is turned on.
    pub fn zoom(&mut self, dy: f32, up: f32) {
        if self.free {
            let was = self.now.zoom;
            self.now.zoom = step_zoom(was, dy);
            let seen = (self.camera.fov * RADIANS / 2.).tan() * self.distance;
            // no nearer than he was, the page's own middle is in the middle
            let most = seen * (1. - self.now.zoom).max(0.);
            self.now.lift = (self.now.lift + up.clamp(-1., 1.) * seen * (was - self.now.zoom)).clamp(-most, most);
        }
    }

    pub fn reset(&mut self) {
        self.now = self.home;
    }

    /// Where the camera stands and where it looks now: position and angles in the game's axes.
    pub fn at(&self) -> (Point, Point) {
        let [x, y, z] = [self.target[0], self.target[1], self.target[2] + self.now.lift];
        let distance = self.distance * self.now.zoom;
        let flat = self.now.tilt.cos() * distance;
        // orbit.ts swaps y and z for camera.ts's axes and back
        let (cx, cy, cz) = (x + self.view.0 * flat, z + self.now.tilt.sin() * distance, y + self.view.1 * flat);
        ([cx, cz, cy], [self.now.tilt / RADIANS, self.camera.angles[1], self.camera.angles[2]])
    }

    /// Nobody has moved it.
    pub fn is_home(&self) -> bool {
        self.now == self.home
    }

    /// The view as it is, kept while what stands there changes.
    pub fn state(&self) -> Pose {
        self.now
    }

    pub fn restore(&mut self, state: Pose) {
        self.now = state;
    }
}

/// The keys held on the map, by their place on the keyboard.
#[derive(Default)]
pub struct Keys {
    held: Vec<char>,
    pub fast: bool,
}

impl Keys {
    /// The place of a key that moves the camera; the Russian layout names the same keys its own way.
    fn place(key: &str) -> Option<char> {
        Some(match key.to_lowercase().as_str() {
            "w" | "ц" => 'w',
            "a" | "ф" => 'a',
            "s" | "ы" => 's',
            "d" | "в" => 'd',
            _ => return None,
        })
    }

    /// Whether the key is one of these.
    pub fn down(&mut self, key: &str) -> bool {
        let Some(place) = Keys::place(key) else { return false };
        if !self.held.contains(&place) {
            self.held.push(place);
        }
        true
    }

    pub fn up(&mut self, key: &str) {
        let place = Keys::place(key);
        self.held.retain(|k| Some(*k) != place);
    }

    pub fn clear(&mut self) {
        *self = Keys::default();
    }

    /// Where the keys held walk: ahead (W less S) and right (D less A).
    pub fn walk(&self) -> (f32, f32) {
        let on = |k: char| if self.held.contains(&k) { 1. } else { 0. };
        (on('w') - on('s'), on('d') - on('a'))
    }
}

/// game-view.ts frame(): the frame's size in pixels for a stage of `w` by `h` points.
pub fn frame_size(w: f32, h: f32, scale: f32) -> (u32, u32) {
    let scale = scale.min(LARGEST / w.max(h).max(1.));
    ((w * scale).round().max(1.) as u32, (h * scale).round().max(1.) as u32)
}

/// When to wake next: a beat after the last wake was due, so a late one does not slow the rest,
/// or a beat from now once that is past.
pub fn next_wake(due: Instant, now: Instant) -> Instant {
    let next = due + BEAT;
    if next > now { next } else { now + BEAT }
}

/// The yaw he is shown at, some seconds on: he follows the hand and slows down as he gets there.
/// Letting go does not throw him.
pub fn follow(yaw: f32, to: f32, seconds: f32) -> f32 {
    yaw + (to - yaw) * (FOLLOW * seconds).clamp(0., 1.)
}

/// One motion of the list: the file's name, its activity and the modifiers that tell it apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub name: String,
    pub act: String,
    pub mods: Vec<String>,
}

/// motion-label.ts motionAct: an activity without its prefix, an ability's number split off.
pub fn motion_act(act: &str) -> (String, Option<String>) {
    let short = act.strip_prefix("ACT_DOTA_").unwrap_or(act);
    let ability = ["CAST_ABILITY_", "OVERRIDE_ABILITY_", "CHANNEL_ABILITY_"]
        .iter()
        .find_map(|p| short.strip_prefix(p))
        .and_then(|r| r.chars().next().filter(char::is_ascii_digit))
        .map(String::from);
    let mut base = short.to_string();
    if base.starts_with("ATTACK") && base.len() == 7 && base.ends_with(|c: char| c.is_ascii_digit()) {
        base = "ATTACK".into();
    }
    if base.len() > 2 && base.as_bytes()[base.len() - 2] == b'_' && base.ends_with(|c: char| c.is_ascii_digit()) {
        base.truncate(base.len() - 2);
    }
    (base, ability)
}

/// motion-label.ts fileLabel: a sequence's own name, the "_anim" off the end.
fn file_label(name: &str) -> String {
    let text = name.strip_suffix("_anim").unwrap_or(name).replace('_', " ");
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// motion-label.ts motionLabels: a label for each motion, in their order, numbered when several
/// come out the same.
pub fn motion_labels(motions: &[Named], word: &dyn Fn(&str, Option<&str>) -> Option<String>) -> Vec<String> {
    let plain: Vec<String> = motions
        .iter()
        .map(|m| {
            let (act, ability) = motion_act(&m.act);
            match word(&act, ability.as_deref()) {
                Some(w) if m.mods.is_empty() => w,
                Some(w) => format!("{w} ({})", m.mods.join(", ")),
                None => file_label(&m.name),
            }
        })
        .collect();
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    plain
        .iter()
        .map(|l| {
            if plain.iter().filter(|x| *x == l).count() < 2 {
                return l.clone();
            }
            let n = seen.entry(l.as_str()).or_insert(0);
            *n += 1;
            format!("{l} {n}")
        })
        .collect()
}

/// The activity in the window's language (stage-tools.tsx activityWord); None for one it has no word for.
pub fn activity_word(act: &str, ability: Option<&str>) -> Option<String> {
    use crate::L;
    if let Some(a) = ability {
        return Some(L!("Способность {0}", a));
    }
    Some(match act {
        "LOADOUT" => L!("Стойка"),
        "LOADOUT_RARE" => L!("Редкая стойка"),
        "SPAWN" => L!("Появление"),
        "IDLE" => L!("Покой"),
        "IDLE_RARE" => L!("Редкий покой"),
        "RUN" => L!("Бег"),
        "ATTACK" => L!("Атака"),
        "TAUNT" => L!("Насмешка"),
        "VICTORY" => L!("Победа"),
        "DEFEAT" => L!("Поражение"),
        "DIE" => L!("Смерть"),
        "FLAIL" => L!("В воздухе"),
        "DISABLED" => L!("Оглушение"),
        "TELEPORT" => L!("Телепорт"),
        "TELEPORT_END" => L!("Конец телепорта"),
        "GENERIC_CHANNEL" => L!("Каст с удержанием"),
        "CAPTURE" => L!("Портрет"),
        "VERSUS" => L!("Перед боем"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> GameCamera {
        GameCamera { position: [-500., 0., 200.], angles: [20., 0., 0.], fov: 40. }
    }

    #[test]
    fn a_narrow_stage_sends_the_camera_back_and_a_wide_one_does_not() {
        let o = Orbit::new(cam());
        assert_eq!(o.clone().free(1.3, 1600., 900.).at(), o.at());
        assert_eq!(o.clone().free(1.3, 0., 0.).at(), o.at());
        let narrow = o.clone().free(1.3, 420., 630.);
        assert!((narrow.distance / o.distance - 1.95).abs() < 0.01 && narrow.is_home());
    }

    #[test]
    fn zoom_notches_stay_inside_the_range() {
        let mut z = 1.;
        for _ in 0..200 {
            z = step_zoom(z, NOTCH_PX);
        }
        assert_eq!(z, ZOOM.1);
        for _ in 0..200 {
            z = step_zoom(z, -NOTCH_PX);
        }
        assert_eq!(z, ZOOM.0);
        assert_eq!(step_zoom(1., 0.), 1.);
    }

    #[test]
    fn a_notch_in_small_steps_zooms_as_far_as_a_whole_one() {
        let glided = (0..20).fold(1., |z, _| step_zoom(z, -NOTCH_PX / 20.));
        assert!((glided - step_zoom(1., -NOTCH_PX)).abs() < 1e-4, "{glided}");
    }

    #[test]
    fn tilt_is_held_between_its_limits() {
        assert_eq!(clamp_tilt(5.), TILT.1);
        assert_eq!(clamp_tilt(-5.), TILT.0);
    }

    #[test]
    fn the_home_view_is_the_game_camera() {
        let o = Orbit::new(cam());
        let (p, a) = o.at();
        for i in 0..3 {
            assert!((p[i] - cam().position[i]).abs() < 0.01, "{p:?}");
        }
        assert!((a[0] - 20.).abs() < 0.01);
    }

    #[test]
    fn a_heros_camera_stands_where_the_game_puts_it_and_a_free_one_comes_back() {
        let moved = |mut o: Orbit| {
            let home = o.at();
            o.tilt(0.3);
            o.zoom(-NOTCH_PX, 0.);
            let away = o.at() != home;
            o.reset();
            assert_eq!(o.at(), home);
            away
        };
        assert!(!moved(Orbit::new(cam())));
        let mut o = Orbit::new(cam());
        o.look_around(true);
        assert!(moved(o.clone()));
        o.zoom(-300., 0.5);
        let up = o.now.lift;
        assert!(up > 0., "it looks where the pointer is");
        o.zoom(900., 0.);
        assert_eq!(o.now.lift, 0., "and at the middle again from afar");
        o.look_around(false);
        assert!(o.is_home() && !moved(o), "the camera is the game's again");
        assert!(moved(Orbit::new(cam()).free(1.3, 1600., 900.)));
    }

    #[test]
    fn the_keys_walk_the_map_in_either_layout() {
        let walked = |key: &str| {
            let mut keys = Keys::default();
            assert!(keys.down(key));
            keys.walk()
        };
        assert_eq!((walked("w"), walked("ц")), ((1., 0.), (1., 0.)));
        assert_eq!(walked("a"), (0., -1.));
        assert!(!Keys::default().down("x"));
    }

    #[test]
    fn a_frame_is_never_larger_than_its_longest_side() {
        assert_eq!(frame_size(400., 300., 1.), (400, 300));
        assert_eq!(frame_size(3200., 800., 2.), (1600, 400));
        assert_eq!(frame_size(0., 0., 1.), (1, 1));
    }

    #[test]
    fn a_late_wake_does_not_slow_the_ones_after_it() {
        let due = Instant::now();
        assert_eq!(next_wake(due, due + Duration::from_millis(5)), due + BEAT);
        // far behind: no burst of wakes to catch up
        let late = due + Duration::from_secs(1);
        assert_eq!(next_wake(due, late), late + BEAT);
    }

    #[test]
    fn the_hero_follows_the_hand_and_stops_where_it_left_him() {
        assert_eq!(follow(1., 2., 0.0625), 1.5);
        // a long frame does not carry him past it
        assert_eq!(follow(1., 2., 1.), 2.);
        assert_eq!(follow(2., 2., 0.1), 2.);
    }

    #[test]
    fn an_activity_loses_its_prefix_and_its_number() {
        assert_eq!(motion_act("ACT_DOTA_ATTACK2"), ("ATTACK".to_string(), None));
        assert_eq!(motion_act("ACT_DOTA_IDLE_RARE"), ("IDLE_RARE".to_string(), None));
        assert_eq!(motion_act("ACT_DOTA_CAST_ABILITY_3"), ("CAST_ABILITY".to_string(), Some("3".to_string())));
        assert_eq!(motion_act("ACT_DOTA_RUN"), ("RUN".to_string(), None));
    }

    #[test]
    fn equal_labels_are_numbered_and_unknown_ones_use_the_file_name() {
        let n = |name: &str, act: &str| Named { name: name.into(), act: act.into(), mods: vec![] };
        let list = [n("a_anim", "ACT_DOTA_ATTACK"), n("b_anim", "ACT_DOTA_ATTACK2"), n("odd_one_anim", "ACT_DOTA_X")];
        let word = |act: &str, _: Option<&str>| (act == "ATTACK").then(|| "Hit".to_string());
        assert_eq!(motion_labels(&list, &word), vec!["Hit 1", "Hit 2", "Odd one"]);
    }

    #[test]
    fn modifiers_are_named_beside_the_word() {
        let m = Named { name: "x".into(), act: "ACT_DOTA_IDLE".into(), mods: vec!["ti8".into(), "x".into()] };
        let word = |_: &str, _: Option<&str>| Some("Idle".to_string());
        assert_eq!(motion_labels(&[m], &word), vec!["Idle (ti8, x)"]);
    }
}
