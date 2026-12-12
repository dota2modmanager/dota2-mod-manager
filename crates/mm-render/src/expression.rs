//! The small programs that work out a shader's constants from a material's parameters: rotate the
//! texture coordinates, take a colour out of sRGB, prefer what the game's code supplies.
//!
//! A program is bytes for a stack machine; every value on the stack is four floats. The opcode
//! numbers are the ones ValveResourceFormat's VfxEval.cs lists.

use crate::{Error, Result};

pub type Value = [f32; 4];

/// What a program can read. Names are hashed (`mm_core::material::attribute_token`).
pub trait Inputs {
    /// A parameter of the material, or the shader's default for it.
    fn parameter(&self, token: u32) -> Option<Value>;
    /// A value the game's code supplies while it runs; None when nobody did.
    fn attribute(&self, token: u32) -> Option<Value>;
    /// A material switch (`F_...`) by its place in the shader's list.
    fn feature(&self, index: usize) -> i64;
    fn time(&self) -> f32 {
        0.0
    }
}

fn err<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Material(m.into()))
}

pub fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn map(a: Value, f: impl Fn(f32) -> f32) -> Value {
    a.map(f)
}

fn zip(a: Value, b: Value, f: impl Fn(f32, f32) -> f32) -> Value {
    std::array::from_fn(|i| f(a[i], b[i]))
}

fn dot(a: Value, b: Value, n: usize) -> Value {
    [(0..n).map(|i| a[i] * b[i]).sum(); 4]
}

struct Machine {
    stack: Vec<Value>,
    locals: [Value; 256],
}

impl Machine {
    fn pop(&mut self) -> Result<Value> {
        match self.stack.pop() {
            Some(v) => Ok(v),
            None => err("an expression took more values than it had"),
        }
    }

    fn one(&mut self, f: impl Fn(f32) -> f32) -> Result<()> {
        let a = self.pop()?;
        self.stack.push(map(a, f));
        Ok(())
    }

    fn two(&mut self, f: impl Fn(f32, f32) -> f32) -> Result<()> {
        let (b, a) = (self.pop()?, self.pop()?);
        self.stack.push(zip(a, b, f));
        Ok(())
    }

    fn call(&mut self, function: u8, time: f32) -> Result<()> {
        match function {
            0x00 => self.one(f32::sin),
            0x01 => self.one(f32::cos),
            0x02 => self.one(f32::tan),
            0x03 => self.one(|v| v - v.floor()),
            0x04 => self.one(f32::floor),
            0x05 => self.one(f32::ceil),
            0x06 => self.one(|v| v.clamp(0.0, 1.0)),
            0x07 => {
                let (high, low, v) = (self.pop()?, self.pop()?, self.pop()?);
                self.stack.push(std::array::from_fn(|i| v[i].max(low[i]).min(high[i])));
                Ok(())
            }
            0x08 => {
                let (t, b, a) = (self.pop()?, self.pop()?, self.pop()?);
                self.stack.push(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t[i]));
                Ok(())
            }
            0x09..=0x0b => {
                let (b, a) = (self.pop()?, self.pop()?);
                self.stack.push(dot(a, b, 4 - usize::from(function - 0x09)));
                Ok(())
            }
            0x0c => self.one(f32::ln),
            0x0d => self.one(f32::log2),
            0x0e => self.one(f32::log10),
            0x0f => self.one(f32::exp),
            0x10 => self.one(f32::exp2),
            0x11 => self.one(f32::sqrt),
            0x12 => self.one(|v| v.sqrt().recip()),
            0x13 => self.one(|v| if v == 0.0 { 0.0 } else { v.signum() }),
            0x14 => self.one(f32::abs),
            0x15 => self.two(f32::powf),
            0x16 => self.two(|edge, v| f32::from(v >= edge)),
            0x18..=0x1a => {
                // float4, float3, float2: one component from each value
                let mut made = [0.0; 4];
                for i in (0..4 - usize::from(function - 0x18)).rev() {
                    made[i] = self.pop()?[0];
                }
                self.stack.push(made);
                Ok(())
            }
            0x1b => {
                self.stack.push([time; 4]);
                Ok(())
            }
            0x1c => self.two(f32::min),
            0x1d => self.two(f32::max),
            0x1e => self.one(linear_to_srgb),
            0x1f => self.one(srgb_to_linear),
            0x21 => {
                let a = self.pop()?;
                let length = dot(a, a, 3)[0].sqrt();
                self.stack.push(map(a, |v| if length > 0.0 { v / length } else { 0.0 }));
                Ok(())
            }
            0x22 => {
                let a = self.pop()?;
                self.stack.push(dot(a, a, 3).map(f32::sqrt));
                Ok(())
            }
            0x23 => self.one(|v| v * v),
            _ => err(format!("an expression calls function {function:#x}, which is not known here yet")),
        }
    }
}

/// The program's answer. A shorter vector leaves the rest of the four at whatever it was made of.
pub fn evaluate(code: &[u8], inputs: &dyn Inputs) -> Result<Value> {
    let mut m = Machine { stack: Vec::new(), locals: [[0.0; 4]; 256] };
    let mut at = 0;
    // a program jumps forward only; one that does not is broken, and this stops it
    for _ in 0..code.len().max(1) * 2 {
        let Some(&op) = code.get(at) else { break };
        let bytes = |from: usize, n: usize| match code.get(at + from..at + from + n) {
            Some(b) => Ok(b),
            None => err("an expression is cut short"),
        };
        let word = |from: usize| bytes(from, 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])));
        let token = || bytes(1, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let truth = |v: bool| f32::from(v);
        let mut next = at + 1;
        match op {
            0x00 => return m.pop(),
            0x02 => next = word(1)?,
            0x04 => {
                let yes = m.pop()?[0] != 0.0;
                next = word(if yes { 1 } else { 3 })?;
            }
            0x06 => {
                m.call(bytes(1, 2)?[0], inputs.time())?;
                next = at + 3;
            }
            0x07 => {
                m.stack.push([f32::from_bits(token()?); 4]);
                next = at + 5;
            }
            0x08 => {
                m.locals[usize::from(bytes(1, 1)?[0])] = m.pop()?;
                next = at + 2;
            }
            0x09 => {
                m.stack.push(m.locals[usize::from(bytes(1, 1)?[0])]);
                next = at + 2;
            }
            0x0c => m.one(|v| truth(v == 0.0))?,
            0x0d => m.two(|a, b| truth(a == b))?,
            0x0e => m.two(|a, b| truth(a != b))?,
            0x0f => m.two(|a, b| truth(a > b))?,
            0x10 => m.two(|a, b| truth(a >= b))?,
            0x11 => m.two(|a, b| truth(a < b))?,
            0x12 => m.two(|a, b| truth(a <= b))?,
            0x13 => m.two(|a, b| a + b)?,
            0x14 => m.two(|a, b| a - b)?,
            0x15 => m.two(|a, b| a * b)?,
            0x16 => m.two(|a, b| a / b)?,
            0x17 => m.two(|a, b| a % b)?,
            0x18 => m.one(|v| -v)?,
            0x19 => {
                m.stack.push(inputs.attribute(token()?).unwrap_or_default());
                next = at + 5;
            }
            0x1a => {
                m.stack.push([inputs.feature(usize::from(bytes(1, 1)?[0])) as f32; 4]);
                next = at + 2;
            }
            0x1d => {
                let name = token()?;
                let Some(v) = inputs.parameter(name) else {
                    return err(format!("an expression reads parameter {name:#x}, which the shader does not list"));
                };
                m.stack.push(v);
                next = at + 5;
            }
            0x1e => {
                let (order, a) = (bytes(1, 1)?[0], m.pop()?);
                m.stack.push(std::array::from_fn(|i| a[usize::from(order >> (2 * i) & 3)]));
                next = at + 2;
            }
            0x1f => {
                m.stack.push([truth(inputs.attribute(token()?).is_some()); 4]);
                next = at + 5;
            }
            _ => return err(format!("an expression has opcode {op:#x}, which is not known here yet")),
        }
        at = next;
    }
    err("an expression never returns")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Given {
        parameters: Vec<(u32, Value)>,
        attribute: Option<Value>,
    }

    impl Inputs for Given {
        fn parameter(&self, token: u32) -> Option<Value> {
            self.parameters.iter().find(|p| p.0 == token).map(|p| p.1)
        }
        fn attribute(&self, _: u32) -> Option<Value> {
            self.attribute
        }
        fn feature(&self, index: usize) -> i64 {
            i64::from(index == 1)
        }
    }

    fn float(v: f32) -> Vec<u8> {
        [vec![0x07], v.to_le_bytes().to_vec()].concat()
    }

    /// `exists(attribute) ? attribute : srgb(parameter)`, the shape of the game's colour parameters.
    #[test]
    fn the_games_code_wins_over_the_material() {
        let mut code = vec![0x1f, 9, 0, 0, 0, 0x04, 10, 0, 18, 0];
        code.extend([0x19, 9, 0, 0, 0, 0x02, 26, 0]);
        code.extend([0x1d, 5, 0, 0, 0, 0x06, 0x1f, 0, 0x00]);
        let mut given = Given { parameters: vec![(5, [0.735357, 1.0, 0.0, 0.0])], attribute: None };
        let v = evaluate(&code, &given).unwrap();
        assert!((v[0] - 0.5).abs() < 1e-4 && v[1] == 1.0, "{v:?}");
        given.attribute = Some([0.25; 4]);
        assert_eq!(evaluate(&code, &given).unwrap(), [0.25; 4]);
    }

    #[test]
    fn a_turn_becomes_a_matrix() {
        // xxyy of the scale times float4(cos, -sin, sin, cos) with no turn
        let mut code = vec![0x1d, 1, 0, 0, 0, 0x1e, 0x50];
        code.extend([float(1.0), float(-0.0), float(0.0), float(1.0)].concat());
        code.extend([0x06, 0x18, 0, 0x15, 0x00]);
        let given = Given { parameters: vec![(1, [2.0, 3.0, 0.0, 0.0])], attribute: None };
        assert_eq!(evaluate(&code, &given).unwrap(), [2.0, 0.0, 0.0, 3.0]);
    }

    #[test]
    fn a_broken_program_is_an_error() {
        let given = Given { parameters: vec![], attribute: None };
        for code in [&[0x02, 0, 0][..], &[0x13, 0], &[0x07, 1], &[0xee], &[0x1d, 1, 0, 0, 0, 0], &[]] {
            assert!(evaluate(code, &given).is_err(), "{code:?}");
        }
    }
}
