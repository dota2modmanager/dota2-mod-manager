//! What a compiled shader says of itself: the name of its entry point, the places of its vertex
//! inputs and the shape of the pictures it reads.

use std::collections::HashMap;

use crate::scene::Shape;

const ENTRY_POINT: u32 = 15;
const TYPE_IMAGE: u32 = 25;
const TYPE_POINTER: u32 = 32;
const VARIABLE: u32 = 59;
const DECORATE: u32 = 71;
const LOCATION: u32 = 30;
const BINDING: u32 = 33;
const DESCRIPTOR_SET: u32 = 34;
const INPUT: u32 = 1;

#[derive(Debug, Default, PartialEq)]
pub struct Interface {
    pub entry: String,
    /// The locations of the inputs, the lowest first.
    pub inputs: Vec<u32>,
    /// Set, binding and shape. A volume says one slice.
    pub pictures: Vec<(u32, u32, Shape)>,
}

impl Interface {
    pub fn read(words: &[u32]) -> Interface {
        let mut out = Interface::default();
        let mut marks: HashMap<(u32, u32), u32> = HashMap::new();
        let (mut shapes, mut pointers) = (HashMap::new(), HashMap::new());
        let mut variables = Vec::new();
        let mut at = 5;
        while let Some(&head) = words.get(at) {
            let size = ((head >> 16) as usize).max(1);
            let Some(given) = words.get(at + 1..at + size) else { break };
            match (head & 0xffff, given) {
                (ENTRY_POINT, [_, _, name @ ..]) => {
                    let bytes = name.iter().flat_map(|w| w.to_le_bytes()).take_while(|b| *b != 0).collect();
                    out.entry = String::from_utf8(bytes).unwrap_or_default();
                }
                (DECORATE, [id, mark, value, ..]) => {
                    marks.insert((*id, *mark), *value);
                }
                (TYPE_IMAGE, [id, _, dimensions, ..]) => {
                    let shape = match dimensions {
                        2 => Shape::Volume(1),
                        3 => Shape::Cube,
                        _ => Shape::Flat,
                    };
                    shapes.insert(*id, shape);
                }
                (TYPE_POINTER, [id, _, to]) => {
                    pointers.insert(*id, *to);
                }
                (VARIABLE, [kind, id, storage, ..]) => variables.push((*kind, *id, *storage)),
                _ => {}
            }
            at += size;
        }
        for (kind, id, storage) in variables {
            let mark = |m: u32| marks.get(&(id, m)).copied();
            if storage == INPUT {
                // the built-in ones have no location
                out.inputs.extend(mark(LOCATION));
            } else if let (Some(set), Some(binding)) = (mark(DESCRIPTOR_SET), mark(BINDING)) {
                let shape = pointers.get(&kind).and_then(|to| shapes.get(to));
                out.pictures.extend(shape.map(|s| (set, binding, *s)));
            }
        }
        out.inputs.sort_unstable();
        out
    }
}

/// A pixel shader of the G-buffer made to answer what blooms, as `bloom_dota` takes it: the colour by the
/// bloom and the light of its own, both in the second picture. None for one that does not write both.
pub fn blooming(words: &[u32]) -> Option<Vec<u32>> {
    const OUTPUT: u32 = 3;
    const TYPE_FLOAT: u32 = 22;
    const TYPE_VECTOR: u32 = 23;
    const CONSTANT: u32 = 43;
    const IMPORT: u32 = 11;
    const FUNCTION: u32 = 54;
    const RETURN: u32 = 253;
    const LOAD: u32 = 61;
    const STORE: u32 = 62;
    const EXTRACT: u32 = 81;
    const MULTIPLY: u32 = 133;
    const SCALE: u32 = 142;
    const EXTENDED: u32 = 12;
    const CLAMP: u32 = 43;
    let op = |code: u32, given: &[u32]| [&[(given.len() as u32 + 1) << 16 | code][..], given].concat();
    let (mut entry, mut library, mut float, mut four) = (None, None, None, None);
    let (mut placed, mut outputs, mut functions, mut returns) = (HashMap::new(), Vec::new(), Vec::new(), Vec::new());
    let mut at = 5;
    while let Some(&head) = words.get(at) {
        let size = ((head >> 16) as usize).max(1);
        match (head & 0xffff, words.get(at + 1..at + size)?) {
            (ENTRY_POINT, [_, id, ..]) => entry = Some(*id),
            (IMPORT, [id, name @ ..]) if name.first() == Some(&u32::from_le_bytes(*b"GLSL")) => library = Some(*id),
            (TYPE_FLOAT, [id, 32, ..]) => float = Some(*id),
            (TYPE_VECTOR, [id, of, 4]) if Some(*of) == float => four = Some(*id),
            (DECORATE, [id, LOCATION, place]) => {
                placed.insert(*id, *place);
            }
            (VARIABLE, [_, id, OUTPUT, ..]) => outputs.push(*id),
            (FUNCTION, [_, id, ..]) => functions.push((*id, at)),
            (RETURN, _) if functions.last().map(|f| f.0) == entry => returns.push(at),
            _ => {}
        }
        at += size;
    }
    let out = |place: u32| outputs.iter().copied().find(|id| placed.get(id) == Some(&place));
    let (float, four, library, first) = (float?, four?, library?, functions.first()?.1);
    let (color, terms) = (out(0)?, out(1)?);
    let mut next = *words.get(3)?;
    let mut new = || {
        next += 1;
        next - 1
    };
    let (none, whole) = (new(), new());
    let mut made = words[..first].to_vec();
    made.extend(op(CONSTANT, &[float, none, 0f32.to_bits()]));
    made.extend(op(CONSTANT, &[float, whole, 1f32.to_bits()]));
    let mut from = first;
    for end in returns {
        made.extend(&words[from..end]);
        from = end;
        let [had, term, bloom, own, both, share, done] = std::array::from_fn(|_| new());
        made.extend(op(LOAD, &[four, had, color]));
        made.extend(op(LOAD, &[four, term, terms]));
        made.extend(op(EXTRACT, &[float, own, term, 1]));
        made.extend(op(EXTRACT, &[float, bloom, term, 2]));
        made.extend(op(MULTIPLY, &[float, both, bloom, own]));
        made.extend(op(EXTENDED, &[float, share, library, CLAMP, both, none, whole]));
        made.extend(op(SCALE, &[four, done, had, share]));
        made.extend(op(STORE, &[color, done]));
    }
    made.extend(&words[from..]);
    made[3] = next;
    Some(made)
}

/// The three ways a pixel shader leaves a pixel out.
const LEFT_OUT: [u32; 3] = [252, 4416, 5380];

/// Whether a pixel shader ever leaves a pixel out, as those of leaves and hair do.
pub fn discards(words: &[u32]) -> bool {
    let mut at = 5;
    while let Some(&head) = words.get(at) {
        if LEFT_OUT.contains(&(head & 0xffff)) {
            return true;
        }
        at += ((head >> 16) as usize).max(1);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shader_that_leaves_pixels_out_is_told_by_its_code_not_its_numbers() {
        let start = [0x0723_0203, 0x0001_0500, 0, 99, 0];
        // a constant that happens to hold the number of the operation
        let plain = [&start[..], &[4 << 16 | 43, 7, 8, 1 << 16 | 252]].concat();
        assert!(!discards(&plain));
        assert!(discards(&[&plain[..], &[1 << 16 | 252]].concat()));
    }

    #[test]
    fn a_shader_tells_its_inputs_and_pictures() {
        let op = |code: u32, given: &[u32]| {
            let mut words = vec![(given.len() as u32 + 1) << 16 | code];
            words.extend(given);
            words
        };
        let words = [
            vec![0x0723_0203, 0x0001_0500, 0, 99, 0],
            op(ENTRY_POINT, &[0, 4, u32::from_le_bytes(*b"main"), 0, 20, 21]),
            op(DECORATE, &[20, LOCATION, 5]),
            op(DECORATE, &[21, LOCATION, 0]),
            op(DECORATE, &[30, DESCRIPTOR_SET, 1]),
            op(DECORATE, &[30, BINDING, 33]),
            op(TYPE_IMAGE, &[8, 7, 3, 0, 0, 0, 1, 0]),
            op(TYPE_POINTER, &[9, 0, 8]),
            op(TYPE_POINTER, &[10, INPUT, 7]),
            op(VARIABLE, &[10, 20, INPUT]),
            op(VARIABLE, &[10, 21, INPUT]),
            op(VARIABLE, &[9, 30, 0]),
        ]
        .concat();
        let want = Interface { entry: "main".into(), inputs: vec![0, 5], pictures: vec![(1, 33, Shape::Cube)] };
        assert_eq!(Interface::read(&words), want);
        // a shader cut short says what it had time to say
        assert_eq!(Interface::read(&words[..words.len() - 2]).inputs, vec![0, 5]);
    }
    #[test]
    fn a_shader_of_the_g_buffer_is_made_to_answer_its_bloom() {
        let op = |code: u32, given: &[u32]| [&[(given.len() as u32 + 1) << 16 | code][..], given].concat();
        let words = [
            vec![0x0723_0203, 0x0001_0500, 0, 99, 0],
            op(11, &[1, u32::from_le_bytes(*b"GLSL"), 0]),
            op(ENTRY_POINT, &[4, 4, u32::from_le_bytes(*b"main"), 0, 20, 21]),
            op(DECORATE, &[20, LOCATION, 0]),
            op(DECORATE, &[21, LOCATION, 1]),
            op(22, &[6, 32]),
            op(23, &[7, 6, 4]),
            op(VARIABLE, &[8, 20, 3]),
            op(VARIABLE, &[8, 21, 3]),
            op(54, &[2, 4, 0, 3]),
            op(253, &[]),
            op(56, &[]),
        ];
        let words = words.concat();
        let store = [3 << 16 | 62, 20];
        let made = blooming(&words).unwrap();
        assert!(made[3] > words[3], "the new names are past the old");
        assert!(made.windows(2).any(|w| w == store));
        assert_eq!(made[made.len() - 2..], words[words.len() - 2..], "it still returns and ends");
        // one picture only: nothing to take the glow from
        let one: Vec<u32> = words.iter().map(|&w| if w == 1 { 5 } else { w }).collect();
        assert!(blooming(&one).is_none());
    }
}
