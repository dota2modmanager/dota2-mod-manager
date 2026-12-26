//! The loadout's camera and light, as the two constant buffers every draw of a frame shares.
//!
//! The numbers come from the hero's entry in `portraits_full_body_loadout.txt`. Both buffers were
//! compared with a captured frame; a place the hero shaders do not read and nobody has worked out
//! stays zero.

use std::collections::HashMap;

/// `r_dota_shadow_ambient_light`: the game multiplies two of the light's numbers by it.
const AMBIENT_LIGHT: f32 = 1.5;
/// The portrait camera's near plane, which no entry changes.
const NEAR: f32 = 4.0;
/// The side of the shadow picture in pixels, and what it takes in: so much across, so much along the
/// light, around a point at the height of a hero's belt. Chosen by the edges of the game's shadows.
/// With 1024 the shadow on a belt and under a chin was mottled, and boiled as the hero breathed.
pub const SHADOW_SIDE: u32 = 4096;
/// The game's shader softens an edge by steps of a pixel: of a picture with this side, whatever the
/// real one has, or the finer the picture the harder the edges would be.
const SHADOW_STEPS: f32 = 2048.0;
const SHADOW_WIDTH: f32 = 560.0;
const SHADOW_DEPTH: f32 = 1000.0;
const SHADOW_MIDDLE: Vec3 = [0.0, 0.0, 100.0];

pub const VIEW_SIZE: usize = 640;
pub const LIGHT_SIZE: usize = 320;

type Vec3 = [f32; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub camera: Camera,
    /// Pitch, yaw, roll in degrees.
    pub light_angles: Vec3,
    /// Colours are the bytes the file gives, 0 to 255.
    pub light_color: Vec3,
    pub light_scale: f32,
    /// Toward the light, of any length.
    pub ambient_direction: Vec3,
    pub ambient_color: Vec3,
    pub ambient_scale: f32,
    pub shadow_color: Vec3,
    pub shadow_scale: f32,
    pub ground_shadow_scale: f32,
    pub specular_color: Vec3,
    pub specular_direction: Vec3,
    pub specular_power: f32,
    /// The colour of the fog on the pedestal, up to 1.
    pub fog: Vec3,
    /// The colour of the specks in the light over the hero.
    pub rays: Vec3,
    /// Whether the light throws shadows.
    pub shadows: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    /// Pitch, yaw, roll in degrees.
    pub angles: Vec3,
    /// Up and down, in degrees.
    pub fov: f32,
    pub far: f32,
}

impl Camera {
    /// Where it looks, its right and its up.
    pub fn axes(&self) -> [Vec3; 3] {
        let front = ahead(self.angles);
        let right = unit(cross(front, [0.0, 0.0, 1.0]));
        [front, right, cross(right, front)]
    }

    /// Seeing as much farther as it has gone from where the stage put it: what was in sight there
    /// is not cut off from here.
    pub fn away_from(mut self, home: &Camera) -> Camera {
        let gone: f32 = self.position.iter().zip(home.position).map(|(a, b)| (a - b).powi(2)).sum();
        self.far = home.far + gone.sqrt();
        self
    }

    /// Four clip-space corners of a camera-facing square of side `2 * radius` around `center`,
    /// matching `Stage::view` with Vulkan's Y-down NDC. Degenerate when `radius <= 0` or non-finite.
    pub(crate) fn proxy_quad(&self, viewport: [f32; 4], center: Vec3, radius: f32) -> [[f32; 4]; 4] {
        if !(radius > 0.0 && radius.is_finite() && viewport[2] > 0.0 && viewport[3] > 0.0)
            || !center.iter().all(|v| v.is_finite())
        {
            return [[0.0; 4]; 4];
        }
        let [front, right, up] = self.axes();
        // the game measures the radius to a corner of the quad, not to its side
        let radius = radius * std::f32::consts::FRAC_1_SQRT_2;
        let d = [center[0] - self.position[0], center[1] - self.position[1], center[2] - self.position[2]];
        let (vx, vy, vz) = (dot(d, right), dot(d, up), -dot(d, front));
        let zoom = 1.0 / (f64::from(self.fov).to_radians() / 2.0).tan() as f32;
        let depth = self.far / (NEAR - self.far);
        let ax = zoom * viewport[3] / viewport[2];
        // the game's vertex shaders negate Y for Vulkan's top-down viewport
        let ay = -zoom;
        let cz = vz * depth + depth * NEAR;
        let cw = -vz;
        let corner = |sx: f32, sy: f32| [(vx + sx * radius) * ax, (vy + sy * radius) * ay, cz, cw];
        [corner(-1.0, -1.0), corner(1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0)]
    }
}

fn unit(v: Vec3) -> Vec3 {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 {
        v.map(|x| x / length)
    } else {
        v
    }
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Where Source's angles look: x ahead, y to the left, z up, and a positive pitch looks down.
fn ahead(angles: Vec3) -> Vec3 {
    let (pitch, yaw) = (f64::from(angles[0]).to_radians(), f64::from(angles[1]).to_radians());
    [(pitch.cos() * yaw.cos()) as f32, (pitch.cos() * yaw.sin()) as f32, -pitch.sin() as f32]
}

/// The colour of an sRGB byte as light.
fn linear(color: Vec3) -> Vec3 {
    color.map(|c| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

type Matrix = [[f32; 4]; 4];

/// For row vectors: first a, then b.
fn times(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}

fn put(out: &mut [u8], at: usize, values: &[f32]) {
    for (to, v) in out[at..].as_chunks_mut::<4>().0.iter_mut().zip(values) {
        *to = v.to_le_bytes();
    }
}

impl Stage {
    /// `entry` is what `mm_core::hero_showcase::showcase_entry` reads. A key it lacks takes the
    /// default client.dll has for it.
    pub fn read(entry: &HashMap<String, String>) -> Stage {
        let numbers = |key: &str| -> Option<Vec<f32>> {
            entry.get(key)?.split_whitespace().map(|n| n.parse().ok().filter(|n: &f32| n.is_finite())).collect()
        };
        let three = |key: &str| numbers(key).and_then(|n| n.get(..3)?.try_into().ok());
        let one = |key: &str| numbers(key).and_then(|n| n.first().copied());
        // the hero's window on the loadout page has a camera of its own
        let cameras = |key: &str| ["econ_set_preview", "default"].map(|c| format!("cameras/{c}/{key}"));
        let seen = |key: &str| cameras(key).iter().find_map(|k| three(k));
        let view = |key: &str| cameras(key).iter().find_map(|k| one(k)).filter(|v| *v > 0.0);
        let light_angles = three("PortraitLightAngles").unwrap_or([55.38, 143.89, 0.0]);
        Stage {
            shadows: true,
            camera: Camera {
                position: seen("PortraitPosition").unwrap_or([668.1753, 0.0, 79.86814]),
                angles: seen("PortraitAngles").unwrap_or([0.0, 180.0, 0.0]),
                fov: view("PortraitFOV").unwrap_or(15.0),
                far: view("PortraitFar").unwrap_or(2000.0),
            },
            light_angles,
            light_color: three("PortraitLightColor").unwrap_or([255.0; 3]),
            light_scale: one("PortraitLightScale").unwrap_or(1.0),
            ambient_direction: three("PortraitAmbientDirection").unwrap_or([-27.23, -113.79, 24.22]),
            ambient_color: three("PortraitAmbientColor").unwrap_or([79.0, 93.0, 93.0]),
            ambient_scale: one("PortraitAmbientScale").unwrap_or(2.5),
            shadow_color: three("PortraitShadowColor").unwrap_or([56.0; 3]),
            shadow_scale: one("PortraitShadowScale").unwrap_or(1.5),
            ground_shadow_scale: one("PortraitGroundShadowScale").unwrap_or(1.5),
            specular_color: three("PortraitSpecularColor").unwrap_or([255.0; 3]),
            specular_direction: three("PortraitSpecularDirection").unwrap_or([0.0, 0.0, -1.0]),
            specular_power: one("PortraitSpecularPower").unwrap_or(16.0),
            fog: three("GroundfogFXColor").unwrap_or([1.0; 3]),
            rays: three("GodraysFXColor").unwrap_or([1.0; 3]),
        }
    }

    /// Set 3, binding 0.
    pub fn light(&self) -> Vec<u8> {
        let mut out = vec![0; LIGHT_SIZE];
        let mut four = |at: usize, v: Vec3, w: f32| put(&mut out, at, &[v[0], v[1], v[2], w]);
        four(0, ahead(self.light_angles), 0.0);
        four(16, linear(self.light_color).map(|c| c * self.light_scale), self.light_scale);
        four(32, self.specular_direction, self.specular_power);
        four(48, linear(self.specular_color), 0.0);
        four(64, unit(self.ambient_direction), self.ambient_scale * AMBIENT_LIGHT);
        four(80, linear(self.ambient_color), self.ground_shadow_scale * AMBIENT_LIGHT);
        four(96, linear(self.shadow_color), self.shadow_scale);
        four(272, linear(self.shadow_color), 0.0);
        four(288, [0.0; 3], 1.0);
        if self.shadows {
            put(&mut out, 192, onto_shadows(&lamp(self.light_angles)).as_flattened());
            put(&mut out, 256, &[1.0 / SHADOW_STEPS; 2]);
        }
        out
    }

    /// Set 3, binding 1, for what the light sees.
    pub fn view_of_lamp(&self, faces: [u32; 2], seconds: f32) -> Option<Vec<u8>> {
        let side = SHADOW_SIDE as f32;
        let camera = lamp(self.light_angles);
        let turned = turned(&camera);
        let seen = Stage { camera, ..self.clone() };
        let mut out = seen.view([side; 2], [0.0, 0.0, side, side], faces, seconds);
        let onto = times(&turned, &PARALLEL);
        put(&mut out, 0, onto.as_flattened());
        put(&mut out, 192, columns(&PARALLEL).as_flattened());
        put(&mut out, 560, onto.as_flattened());
        self.shadows.then_some(out)
    }

    /// Set 3, binding 0, for a model of the map's effects: the light of the map's zone (its colours
    /// already carry their scales) in the game's axes.
    pub(crate) fn light_of_map(&self, lit: &crate::map_light::Lit) -> Vec<u8> {
        // the scene's x north, y up, z east
        let turned = |v: Vec3| [v[2], v[0], v[1]];
        let mut out = vec![0; LIGHT_SIZE];
        let mut four = |at: usize, v: Vec3, w: f32| put(&mut out, at, &[v[0], v[1], v[2], w]);
        four(0, turned(lit.sun_dir).map(|v| -v), 0.0);
        four(16, lit.sun, 1.0);
        four(32, self.specular_direction, self.specular_power);
        four(48, lit.spec, 0.0);
        four(64, turned(lit.ambient_dir), 1.0);
        four(80, lit.ambient, 1.0);
        four(96, lit.shade_up, 1.0);
        four(272, lit.shade_down, 0.0);
        four(288, [0.0; 3], 1.0);
        out
    }

    /// Set 3, binding 1, for a picture of `size` drawn in its part `viewport` (x, y, width, height).
    pub fn view(&self, size: [f32; 2], viewport: [f32; 4], faces: [u32; 2], seconds: f32) -> Vec<u8> {
        self.view_near(size, viewport, faces, seconds, NEAR)
    }

    /// The same with a near plane of its own: the map's particles share the map's depth.
    pub fn view_near(&self, size: [f32; 2], viewport: [f32; 4], faces: [u32; 2], seconds: f32, near: f32) -> Vec<u8> {
        let Camera { position: eye, fov, far, .. } = self.camera;
        let [front, right, up] = self.camera.axes();
        let turned = turned(&self.camera);
        let mut place = turned;
        place[3] = [-dot(eye, right), -dot(eye, up), dot(eye, front), 1.0];

        let zoom = 1.0 / (f64::from(fov).to_radians() / 2.0).tan() as f32;
        let depth = far / (near - far);
        let lens: Matrix = [
            [zoom * viewport[3] / viewport[2], 0.0, 0.0, 0.0],
            [0.0, zoom, 0.0, 0.0],
            [0.0, 0.0, depth, -1.0],
            [0.0, 0.0, depth * near, 0.0],
        ];
        // the shader takes the camera's place away from a point before this matrix, so it only turns
        let onto = times(&turned, &lens);
        let away = eye.map(|v| -v);

        let mut out = vec![0; VIEW_SIZE];
        put(&mut out, 0, onto.as_flattened());
        put(&mut out, 128, place.as_flattened());
        // this one alone lies by columns
        put(&mut out, 192, columns(&lens).as_flattened());
        // one over how far a point is, off its depth: what soft edges are measured by
        put(&mut out, 264, &[1.0 / far - 1.0 / near, 1.0 / near]);
        put(&mut out, 320, &viewport);
        put(&mut out, 336, &[1.0 / viewport[2], 1.0 / viewport[3], size[0], size[1]]);
        put(&mut out, 352, &[1.0 / size[0], 1.0 / size[1]]);
        put(&mut out, 368, &[0.0, 1.0, near, far]);
        put(&mut out, 384, &away);
        put(&mut out, 400, &[seconds]);
        put(&mut out, 416, &eye);
        put(&mut out, 432, &up);
        put(&mut out, 448, &[front[0], front[1], front[2], 1.0]);
        put(&mut out, 464, &[far * near, far - near, -far]);
        put(&mut out, 480, &faces.map(|v| v as f32));
        put(&mut out, 528, &[1.0 / size[0], 1.0 / size[1], viewport[2] / size[0], viewport[3] / size[1]]);
        put(&mut out, 544, &away);
        put(&mut out, 560, onto.as_flattened());
        put(&mut out, 624, &[1.0; 4]);
        out
    }
}

/// The camera's turn, for a point its place is taken away from.
fn turned(camera: &Camera) -> Matrix {
    let [front, right, up] = camera.axes();
    let turn = |i: usize| [right[i], up[i], -front[i], 0.0];
    [turn(0), turn(1), turn(2), [0.0, 0.0, 0.0, 1.0]]
}

fn columns(m: &Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| m[j][i]))
}

/// Where the light looks from. Its rays run side by side, the way `PortraitLightAngles` look:
/// compared with the game on 2026-12-25, the shadows of `PortraitLightPosition` and `PortraitLightFOV`
/// come out a third too wide.
fn lamp(angles: Vec3) -> Camera {
    let front = ahead(angles);
    let position = std::array::from_fn(|i| SHADOW_MIDDLE[i] - front[i] * SHADOW_DEPTH / 2.0);
    Camera { position, angles, fov: 1.0, far: SHADOW_DEPTH }
}

/// The lens of the light's picture.
const PARALLEL: Matrix = [
    [2.0 / SHADOW_WIDTH, 0.0, 0.0, 0.0],
    [0.0, 2.0 / SHADOW_WIDTH, 0.0, 0.0],
    [0.0, 0.0, -1.0 / SHADOW_DEPTH, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// Takes a point of the stage to its place in the light's picture and to its depth there, which the
/// shaders want below zero. Each row holds what one of the four is made of.
fn onto_shadows(lamp: &Camera) -> Matrix {
    let [front, right, up] = lamp.axes();
    let row = |axis: Vec3, by: f32, more: f32| {
        let [x, y, z] = axis.map(|a| a * by);
        [x, y, z, more - dot(axis, lamp.position) * by]
    };
    let across = 1.0 / SHADOW_WIDTH;
    [row(right, across, 0.5), row(up, -across, 0.5), row(front, -1.0 / SHADOW_DEPTH, 0.0), [0.0, 0.0, 0.0, 1.0]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_that_goes_back_sees_farther() {
        let home = Camera { position: [600.0, 0.0, 0.0], angles: [0.0, 180.0, 0.0], fov: 15.0, far: 2000.0 };
        assert_eq!(home.clone().away_from(&home), home);
        let back = Camera { position: [2600.0, 0.0, 0.0], ..home.clone() };
        // asked again from there it is the same: it does not grow with every frame
        let once = back.away_from(&home);
        assert_eq!((once.far, once.clone().away_from(&home).far), (4000.0, 4000.0));
    }

    #[test]
    fn an_entry_fills_what_it_names_and_the_rest_is_the_games() {
        let entry = [
            ("PortraitLightColor", "10 20 30"),
            ("PortraitLightScale", "1.45"),
            ("PortraitAmbientScale", "none"),
            ("cameras/default/PortraitPosition", "1 2 3"),
            ("cameras/default/PortraitFOV", "22.5"),
            ("cameras/econ_set_preview/PortraitFOV", "15.000000"),
        ];
        let stage = Stage::read(&entry.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        assert_eq!((stage.light_color, stage.light_scale, stage.ambient_scale), ([10.0, 20.0, 30.0], 1.45, 2.5));
        assert_eq!((stage.camera.position, stage.camera.fov, stage.camera.far), ([1.0, 2.0, 3.0], 15.0, 2000.0));
    }

    #[test]
    fn a_point_lands_in_the_lights_picture_where_the_light_draws_it() {
        let stage = Stage::read(&HashMap::new());
        let lamp = lamp(stage.light_angles);
        let view = stage.view_of_lamp([2, 1], 0.0).unwrap();
        let at = |i: usize| f32::from_le_bytes(view[i * 4..i * 4 + 4].try_into().unwrap());
        for point in [[0.0, 0.0, 0.0], [30.0, -20.0, 120.0], [-40.0, 25.0, 60.0]] {
            let gone: Vec3 = std::array::from_fn(|k| point[k] - lamp.position[k]);
            // as the vertex shader does it: the camera's place taken away, then the first matrix
            let drawn: [f32; 4] = std::array::from_fn(|j| (0..3).map(|i| gone[i] * at(i * 4 + j)).sum::<f32>() + at(12 + j));
            let read = onto_shadows(&lamp).map(|r| r[0] * point[0] + r[1] * point[1] + r[2] * point[2] + r[3]);
            let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} {b} at {point:?}");
            near(read[0] / read[3], 0.5 + 0.5 * drawn[0] / drawn[3]);
            near(read[1] / read[3], 0.5 - 0.5 * drawn[1] / drawn[3]);
            near(-read[2] / read[3], drawn[2] / drawn[3]);
        }
    }

    #[test]
    fn a_proxy_quad_is_square_on_screen_and_matches_vulkan_ndc() {
        let cam = Camera { position: [600.0, 0.0, 80.0], angles: [0.0, 180.0, 0.0], fov: 30.0, far: 2000.0 };
        let viewport = [0.0, 0.0, 800.0, 400.0];
        let q = cam.proxy_quad(viewport, [0.0, 0.0, 80.0], 10.0);
        let ndc = q.map(|c| [c[0] / c[3], c[1] / c[3], c[2] / c[3]]);
        // centered on screen: corners symmetric in X and Y, equal pixel width and height
        assert!((ndc[0][0] + ndc[1][0]).abs() < 1e-6);
        assert!((ndc[0][1] + ndc[2][1]).abs() < 1e-6);
        let px_w = (ndc[1][0] - ndc[0][0]) * 0.5 * viewport[2];
        let px_h = (ndc[0][1] - ndc[2][1]) * 0.5 * viewport[3];
        assert!((px_w - px_h).abs() < 1e-4, "px_w={px_w} px_h={px_h}");
        assert!(ndc[0][2] > 0.0 && ndc[0][2] < 1.0);
        // above camera (+Z) sits toward the top of Vulkan's viewport (negative Y)
        let high = cam.proxy_quad(viewport, [0.0, 0.0, 140.0], 5.0);
        assert!(high[0][1] / high[0][3] < 0.0);
        // nearer point has smaller depth
        let near = cam.proxy_quad(viewport, [300.0, 0.0, 80.0], 10.0);
        assert!(near[0][2] / near[0][3] < ndc[0][2]);
    }
}
