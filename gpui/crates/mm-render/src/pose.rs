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
    /// What it comes in over.
    pub over: Option<Leaving<'a>>,
}

/// The clip before, going out: `share` of it is still there.
#[derive(Clone, Copy)]
pub struct Leaving<'a> {
    pub motions: &'a Animations,
    pub clip: &'a Clip,
    pub seconds: f32,
    pub share: f32,
}

impl<'a> Playing<'a> {
    /// The value of each of the animations' `shapes`.
    pub fn shapes(&self) -> Vec<f32> {
        let mut now = self.motions.shape(self.clip, self.seconds);
        if let Some(old) = &self.over {
            let values = old.motions.shape(old.clip, old.seconds);
            for (name, now) in self.motions.shapes.iter().zip(&mut now) {
                let was = old.motions.shapes.iter().position(|n| n == name).map_or(0.0, |at| values[at]);
                *now += (was - *now) * old.share;
            }
        }
        now
    }

    /// The same, coming in over what played before, which goes on from where it was. `passed` is
    /// the time since the change. The game mixes the two for the shorter of the times their
    /// sequences ask for, slow at both ends.
    pub fn after(self, old: Playing<'a>, passed: f32) -> Playing<'a> {
        let length = old.motions.fades(old.clip)[1].min(self.motions.fades(self.clip)[0]);
        if passed >= length {
            return self;
        }
        let left = 1.0 - passed.max(0.0) / length;
        let share = left * left * (3.0 - 2.0 * left);
        Playing { over: Some(Leaving { motions: old.motions, clip: old.clip, seconds: old.seconds, share }), ..self }
    }
}

/// Each bone's stand in what plays, None for a bone it does not move.
fn moved<'a>(playing: Option<Playing<'a>>) -> impl Fn(&Bone) -> Option<Stand> + 'a {
    let of = |motions: &'a Animations, clip, seconds| (&motions.bones, motions.stand(clip, seconds));
    let now = playing.map(|p| of(p.motions, p.clip, p.seconds));
    let old = playing.and_then(|p| p.over).map(|p| (of(p.motions, p.clip, p.seconds), p.share));
    let find = |(bones, stands): &(&Vec<Bone>, Vec<Stand>), bone: &Bone| {
        let at = bones.iter().position(|b| b.name.eq_ignore_ascii_case(&bone.name))?;
        stands.get(at).copied()
    };
    move |bone| {
        let stand = now.as_ref().and_then(|now| find(now, bone));
        let Some((old, share)) = &old else { return stand };
        let own = Stand { position: bone.position, rotation: bone.rotation, scale: 1.0 };
        match (stand, find(old, bone)) {
            (None, None) => None,
            (stand, old) => Some(stand.unwrap_or(own).toward(&old.unwrap_or(own), *share)),
        }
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
    fn a_clip_comes_in_over_the_one_before() {
        let clip = |name: &str| {
            let mut clip = Clip::default();
            clip.name = name.into();
            clip
        };
        let (walk, stand) = (clip("walk"), clip("stand"));
        let mut motions = Animations::default();
        motions.clips = vec![walk.clone(), stand.clone()];
        let fades = [0.5, 0.1];
        let name = "walk".to_string();
        motions.sequences =
            vec![crate::animation::Sequence { name, activities: vec![], looping: true, clips: vec![0], fades }];
        let play = |clip| Playing { motions: &motions, clip, seconds: 0.0, over: None };
        // walking goes out in 0.1 s, though standing would come in for 0.2 s; the other way it is 0.2
        let share = |now: Playing| now.over.map(|o| o.share);
        assert_eq!(share(play(&stand).after(play(&walk), 0.0)), Some(1.0));
        assert_eq!(share(play(&stand).after(play(&walk), 0.05)), Some(0.5));
        assert_eq!(share(play(&stand).after(play(&walk), 0.1)), None);
        assert!(share(play(&walk).after(play(&stand), 0.1)).is_some_and(|s| (s - 0.5).abs() < 1e-5));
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
