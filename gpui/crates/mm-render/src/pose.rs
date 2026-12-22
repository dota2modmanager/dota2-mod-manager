//! A pose as the vertex shader takes it: for every bone of a mesh, the way from where the mesh was
//! made to where the bone stands now. Matrices are the three rows of a 3x4, for a column on the right.

use crate::animation::{Animations, Clip, Stand};
use crate::model::{Bone, Mesh};

pub type Rows = [f32; 12];

pub const STILL: Rows = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

/// First b, then a.
pub fn joined(a: &Rows, b: &Rows) -> Rows {
    std::array::from_fn(|i| {
        let (row, column) = (i / 4 * 4, i % 4);
        let turned: f32 = (0..3).map(|k| a[row + k] * b[k * 4 + column]).sum();
        turned + if column == 3 { a[row + 3] } else { 0.0 }
    })
}

/// The way back, for a matrix that turns, moves and scales evenly.
pub fn undone(a: &Rows) -> Rows {
    let size = a[0] * a[0] + a[4] * a[4] + a[8] * a[8];
    let by = if size > 1e-12 { 1.0 / size } else { 0.0 };
    std::array::from_fn(|i| {
        let (row, column) = (i / 4, i % 4);
        match column {
            3 => -(0..3).map(|k| a[k * 4 + row] * a[k * 4 + 3]).sum::<f32>() * by,
            _ => a[column * 4 + row] * by,
        }
    })
}

pub fn rows(stand: &Stand) -> Rows {
    let ([x, y, z, w], s, p) = (stand.rotation, stand.scale, stand.position);
    [
        s * (1.0 - 2.0 * (y * y + z * z)),
        s * 2.0 * (x * y - z * w),
        s * 2.0 * (x * z + y * w),
        p[0],
        s * 2.0 * (x * y + z * w),
        s * (1.0 - 2.0 * (x * x + z * z)),
        s * 2.0 * (y * z - x * w),
        p[1],
        s * 2.0 * (x * z - y * w),
        s * 2.0 * (y * z + x * w),
        s * (1.0 - 2.0 * (x * x + y * y)),
        p[2],
    ]
}

/// Bones hung one from another: `place` gives a bone its place in the model at once, `stand` within
/// its parent. A file lists a parent before its children.
fn hung(bones: &[Bone], place: impl Fn(&Bone) -> Option<Rows>, stand: impl Fn(&Bone) -> Option<Stand>) -> Vec<Rows> {
    let mut out: Vec<Rows> = Vec::with_capacity(bones.len());
    for bone in bones {
        let at = place(bone).unwrap_or_else(|| {
            let own = stand(bone).unwrap_or(Stand { position: bone.position, rotation: bone.rotation, scale: 1.0 });
            match bone.parent.and_then(|p| out.get(p)) {
                Some(parent) => joined(parent, &rows(&own)),
                None => rows(&own),
            }
        });
        out.push(at);
    }
    out
}

/// A clip of some animations at a moment, in seconds from its start.
#[derive(Clone, Copy)]
pub struct Playing<'a> {
    pub motions: &'a Animations,
    pub clip: &'a Clip,
    pub seconds: f32,
}

impl Playing<'_> {
    /// The value of each of the animations' `shapes`.
    pub fn shapes(&self) -> Vec<f32> {
        self.motions.shape(self.clip, self.seconds)
    }
}

/// Each bone's stand in what plays, None for a bone it does not move.
fn moved<'a>(playing: Option<Playing<'a>>) -> impl Fn(&Bone) -> Option<Stand> + 'a {
    let stands = playing.map(|p| (&p.motions.bones, p.motions.stand(p.clip, p.seconds)));
    move |bone| {
        let (bones, stands) = stands.as_ref()?;
        let at = bones.iter().position(|b| b.name.eq_ignore_ascii_case(&bone.name))?;
        stands.get(at).copied()
    }
}

/// Where the bones stand in the model at a moment of a clip.
pub fn playing(bones: &[Bone], now: Playing) -> Vec<Rows> {
    hung(bones, |_| None, moved(Some(now)))
}

/// As the mesh was made.
pub fn resting(bones: &[Bone]) -> Vec<Rows> {
    hung(bones, |_| None, |_| None)
}

/// The bones of a worn item: those the hero has too stand where the hero's do, the rest as the
/// item's own clip moves them.
pub fn worn(bones: &[Bone], hero: &[Bone], stands: &[Rows], own: Option<Playing>) -> Vec<Rows> {
    let place = |bone: &Bone| {
        let at = hero.iter().position(|b| b.name.eq_ignore_ascii_case(&bone.name))?;
        stands.get(at).copied()
    };
    hung(bones, place, moved(own))
}

/// The matrices the vertices of the mesh name by number, with the whole model placed by `root`.
pub fn skin(mesh: &Mesh, stands: &[Rows], root: &Rows) -> Vec<Rows> {
    mesh.bones
        .iter()
        .map(|bone| {
            let own = bone.and_then(|b| Some(joined(stands.get(b)?, mesh.inverse_bind.get(b)?.as_ref()?)));
            joined(root, &own.unwrap_or(STILL))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bone(name: &str, parent: Option<usize>, position: [f32; 3]) -> Bone {
        Bone { name: name.into(), parent, position, rotation: [0.0, 0.0, 0.0, 1.0] }
    }

    #[test]
    fn an_item_follows_the_bones_it_shares() {
        let hero = [bone("root", None, [0.0; 3]), bone("Hand_R", Some(0), [1.0, 0.0, 0.0])];
        let item = [bone("hand_r", None, [9.0; 3]), bone("chain", Some(0), [0.0, 2.0, 0.0])];
        // the hand is raised by 5 and turned a quarter about z
        let turn = Stand { position: [0.0, 0.0, 5.0], rotation: [0.0, 0.0, 0.5f32.sqrt(), 0.5f32.sqrt()], scale: 1.0 };
        let stands = worn(&item, &hero, &[STILL, rows(&turn)], None);
        assert_eq!(stands[0], rows(&turn));
        let place = [stands[1][3], stands[1][7], stands[1][11]];
        assert!(place.iter().zip([-2.0, 0.0, 5.0]).all(|(a, b)| (a - b).abs() < 1e-5), "{place:?}");
        assert_eq!(resting(&item)[1][3], 9.0);
    }
}
