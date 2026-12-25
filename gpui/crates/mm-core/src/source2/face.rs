//! Faces: how far each vertex of a mesh moves for a smile, a raised brow, an open jaw.
//!
//! The `MRPH` block of a `.vmdl_c` names the shapes of a mesh. A shape is a rectangle in a picture of
//! the model's (`..._vmorf.vtex`), once for the places of the vertices and once for their normals. A
//! clip moves controllers ("the jaw is down this much"), small programs turn those into the weights
//! of the shapes, and the weighted shapes added up are the picture the vertex shader looks into, at
//! the pixel with the vertex's number.

use crate::kv3::{self, Block, Node};
use crate::ntro;

use super::model::{floats, items, number, text, whole};

/// A picture the shapes lie in, as far as adding them up needs it.
pub trait Picture {
    fn size(&self) -> (u32, u32);
    /// The pixels of the largest level, four bytes each, a row after another.
    fn top(&self) -> Option<&[u8]>;
}

/// What a shape adds to each pixel: the places' four numbers, then the normals'.
type Moves = [[f32; 4]; 2];
/// The same for every vertex of a mesh, a row of the picture after another.
pub type Moved = [Vec<[f32; 4]>; 2];

#[derive(Debug, Clone, Default)]
pub struct Face {
    pub width: usize,
    pub height: usize,
    /// The picture the shapes lie in, by its path in the game.
    pub picture: String,
    /// What a clip moves, by name.
    pub controllers: Vec<String>,
    shapes: Vec<Shape>,
}

#[derive(Debug, Clone, Default)]
struct Shape {
    parts: Vec<Part>,
    weight: Vec<Op>,
}

/// A rectangle of a shape: where it goes, and where in the picture it lies, in parts of its size.
#[derive(Debug, Clone)]
struct Part {
    to: [usize; 2],
    size: [f32; 2],
    from: Vec<Source>,
}

#[derive(Debug, Clone)]
struct Source {
    at: [f32; 2],
    offset: [f32; 4],
    range: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Const(f32),
    Fetch(usize),
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    /// One controller cut into several: the last on the stack says which, the four before it where
    /// its part begins, is full, is full no more and ends.
    Part(usize),
}

impl Face {
    /// The face in a `MRPH` block.
    pub fn read(block: &[u8]) -> Result<Face, String> {
        let kv = kv3::read(block).map_err(|e| format!("face: {e}"))?;
        Self::from_tree(&kv)
    }

    /// The face in a standalone `.vmorf_c` file (KV3 or NTRO).
    pub fn read_file(file: &[u8]) -> Result<Face, String> {
        let kv = ntro::read_data(file).map_err(|e| format!("face: {e}"))?;
        Self::from_tree(&kv)
    }

    fn from_tree(kv: &Block) -> Result<Face, String> {
        let list = |name: &str| items(kv.root.get(name));
        let count = |name: &str| whole(kv, kv.root.get(name)).unwrap_or(0);
        let kinds: Vec<String> = list("m_bundleTypes").iter().map(|n| text(Some(n))).collect();
        let kind = |name: &str| kinds.iter().position(|k| k == name);
        let order = [kind("MORPH_BUNDLE_TYPE_POSITION_SPEED"), kind("MORPH_BUNDLE_TYPE_NORMAL_WRINKLE")];
        let names: Vec<String> = list("m_FlexDesc").iter().map(|d| text(d.get("m_szFacs"))).collect();
        let mut weights: Vec<Vec<Op>> = vec![vec![]; names.len()];
        for rule in list("m_FlexRules") {
            let ops: Option<Vec<Op>> = items(rule.get("m_FlexOps")).iter().map(|o| op(kv, o)).collect();
            let place = whole(kv, rule.get("m_nFlex")).and_then(|i| weights.get_mut(i));
            // models put together by mod tools carry rules with no such operation: that shape rests, and
            // the model is still drawn
            *place.ok_or("face: a rule for no shape")? = ops.unwrap_or_default();
        }
        let shape = |s: &Node| {
            let name = text(s.get("m_name"));
            Shape {
                parts: items(s.get("m_morphRectDatas")).iter().filter_map(|r| part(kv, r, order)).collect(),
                weight: names.iter().position(|n| *n == name).map(|i| weights[i].clone()).unwrap_or_default(),
            }
        };
        Ok(Face {
            width: count("m_nWidth"),
            height: count("m_nHeight"),
            picture: text(kv.root.get("m_pTextureAtlas")),
            controllers: list("m_FlexControllers").iter().map(|c| text(c.get("m_szName"))).collect(),
            shapes: list("m_morphDatas").iter().map(shape).collect(),
        })
    }

    /// How much of each shape shows, given a value for each controller.
    pub fn weights(&self, controls: &[f32]) -> Vec<f32> {
        self.shapes.iter().map(|s| run(&s.weight, controls).filter(|w| w.is_finite()).unwrap_or(0.0)).collect()
    }

    /// The shapes added up, a row after another: first where the vertices go, then their normals.
    pub fn moved(&self, weights: &[f32], picture: &impl Picture) -> Moved {
        let mut out = [vec![[0.0; 4]; self.width * self.height], vec![[0.0; 4]; self.width * self.height]];
        for (shape, &weight) in self.shapes.iter().zip(weights).filter(|(_, w)| **w != 0.0) {
            for part in &shape.parts {
                part.each(self.width, picture, |at, moves| {
                    for (side, by) in out.iter_mut().zip(moves) {
                        if let Some(pixel) = side.get_mut(at) {
                            pixel.iter_mut().zip(by).for_each(|(p, b)| *p += b * weight);
                        }
                    }
                });
            }
        }
        out
    }
}

fn part(kv: &Block, r: &Node, order: [Option<usize>; 2]) -> Option<Part> {
    let real = |n: &Node, name: &str| number(kv, n.get(name)).map(|v| v as f32);
    let sources = items(r.get("m_bundleDatas"));
    let source = |i: Option<usize>| {
        let b = sources.get(i?)?;
        Some(Source {
            at: [real(b, "m_flULeftSrc")?, real(b, "m_flVTopSrc")?],
            offset: floats(kv, b.get("m_offsets"))?,
            range: floats(kv, b.get("m_ranges"))?,
        })
    };
    Some(Part {
        to: [whole(kv, r.get("m_nXLeftDst"))?, whole(kv, r.get("m_nYTopDst"))?],
        size: [real(r, "m_flUWidthSrc")?, real(r, "m_flVHeightSrc")?],
        from: order.into_iter().map_while(source).collect(),
    })
}

impl Part {
    /// Every pixel of the rectangle, by its number in a mesh so wide.
    fn each(&self, width: usize, picture: &impl Picture, mut put: impl FnMut(usize, Moves)) {
        let (pw, ph) = picture.size();
        let (wide, tall) = (pw as f32, ph as f32);
        let whole = |v: f32| v.round() as usize;
        let (columns, rows) = (whole(self.size[0] * wide), whole(self.size[1] * tall));
        let Some(pixels) = picture.top() else { return };
        let starts: Vec<[usize; 2]> =
            self.from.iter().map(|s| [whole(s.at[0] * wide), whole(s.at[1] * tall)]).collect();
        for y in 0..rows {
            for x in 0..columns.min(width.saturating_sub(self.to[0])) {
                let mut moves = [[0.0; 4]; 2];
                for ((out, s), start) in moves.iter_mut().zip(&self.from).zip(&starts) {
                    let at = ((start[1] + y) * pw as usize + start[0] + x) * 4;
                    let Some(p) = pixels.get(at..at + 4) else { continue };
                    *out = std::array::from_fn(|i| f32::from(p[i]) / 255.0 * s.range[i] + s.offset[i]);
                }
                put((self.to[1] + y) * width + self.to[0] + x, moves);
            }
        }
    }
}

fn op(kv: &Block, o: &Node) -> Option<Op> {
    let data = number(kv, o.get("m_Data")).unwrap_or(0.0) as i64;
    Some(match text(o.get("m_OpCode")).as_str() {
        // the bits of a float, written as a whole number
        "FLEX_OP_CONST" => Op::Const(f32::from_bits(data as i32 as u32)),
        "FLEX_OP_FETCH1" => Op::Fetch(data as usize),
        "FLEX_OP_ADD" => Op::Add,
        "FLEX_OP_SUB" => Op::Sub,
        "FLEX_OP_MUL" => Op::Mul,
        "FLEX_OP_DIV" => Op::Div,
        "FLEX_OP_MIN" => Op::Min,
        "FLEX_OP_MAX" => Op::Max,
        "FLEX_OP_NWAY" => Op::Part(data as usize),
        _ => return None,
    })
}

/// None for a program that takes more than there is.
fn run(ops: &[Op], controls: &[f32]) -> Option<f32> {
    let control = |i: usize| controls.get(i).copied().unwrap_or(0.0);
    let mut stack: Vec<f32> = Vec::new();
    for op in ops {
        let value = match *op {
            Op::Const(v) => v,
            Op::Fetch(i) => control(i),
            Op::Part(i) => {
                let v = control(stack.pop()? as usize);
                let [end, less, full, start] = [stack.pop()?, stack.pop()?, stack.pop()?, stack.pop()?];
                let part = if v <= start || v >= end {
                    0.0
                } else if v < full {
                    (v - start) / (full - start)
                } else if v > less {
                    (end - v) / (end - less)
                } else {
                    1.0
                };
                part * control(i)
            }
            _ => {
                let (b, a) = (stack.pop()?, stack.pop()?);
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div if b > 0.0001 => a / b,
                    Op::Div => 0.0,
                    Op::Min => a.min(b),
                    _ => a.max(b),
                }
            }
        };
        stack.push(value);
    }
    stack.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_turns_controllers_into_a_weight() {
        use Op::*;
        // as a model's corrective shape: what one controller leaves of another, never below zero
        let rule = [Fetch(0), Fetch(0), Const(1.0), Mul, Fetch(1), Mul, Sub, Const(0.0), Max];
        assert_eq!(run(&rule, &[0.5, 0.5]), Some(0.25));
        assert_eq!(run(&rule, &[0.5, 2.0]), Some(0.0));
        let part = [Const(0.0), Const(0.5), Const(0.6), Const(1.0), Const(1.0), Part(0)];
        assert_eq!(run(&part, &[0.8, 0.25]), Some(0.4));
        assert_eq!(run(&part, &[0.8, 0.55]), Some(0.8));
        assert_eq!(run(&part, &[0.8, 1.0]), Some(0.0));
        assert_eq!(run(&[Add], &[]), None);
    }

    #[test]
    fn a_rule_that_cannot_be_run_leaves_its_shape_at_rest() {
        let nan = f32::from_bits(-1_i32 as u32);
        let shape = |weight| Shape { parts: vec![], weight };
        let shapes = vec![shape(vec![Op::Fetch(0), Op::Const(nan), Op::Mul]), shape(vec![]), shape(vec![Op::Fetch(0)])];
        assert_eq!(Face { shapes, ..Face::default() }.weights(&[0.5]), [0.0, 0.0, 0.5]);
        let text = r#"{
            m_FlexDesc = [ { m_szFacs = "smile" } ]
            m_FlexControllers = [ { m_szName = "smile" } ]
            m_morphDatas = [ { m_name = "smile" } ]
            m_FlexRules = [ { m_nFlex = 0  m_FlexOps = [ { m_OpCode = "FLEX_OP_FETCH1" m_Data = 0 }, { m_OpCode = 0 m_Data = 14 } ] } ]
        }"#;
        let face = Face::read(&crate::formats::kv3_text::compile(text).unwrap()).unwrap();
        assert_eq!(face.weights(&[1.0]), [0.0]);
    }

    struct Flat {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    }

    impl Picture for Flat {
        fn size(&self) -> (u32, u32) {
            (self.width, self.height)
        }

        fn top(&self) -> Option<&[u8]> {
            Some(&self.pixels)
        }
    }

    #[test]
    fn shapes_add_up_where_they_belong() {
        let picture = Flat { width: 2, height: 1, pixels: vec![255, 0, 51, 0, 0, 255, 0, 0] };
        let source = |x| Source { at: [x, 0.0], offset: [1.0, 0.0, 0.0, 0.0], range: [2.0, 4.0, 5.0, 0.0] };
        let part = Part { to: [1, 1], size: [0.5, 1.0], from: vec![source(0.0), source(0.5)] };
        let shape = Shape { parts: vec![part], weight: vec![Op::Fetch(0)] };
        let face = Face { width: 3, height: 2, shapes: vec![shape.clone(), shape], ..Face::default() };
        let [places, normals] = face.moved(&[0.5, 1.0], &picture);
        let full = |v: &[[f32; 4]]| v.iter().position(|p| *p != [0.0; 4]);
        assert_eq!((full(&places), places[4]), (Some(4), [4.5, 0.0, 1.5, 0.0]));
        assert_eq!((full(&normals), normals[4]), (Some(4), [1.5, 6.0, 0.0, 0.0]));
    }
}
