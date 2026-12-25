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
}
