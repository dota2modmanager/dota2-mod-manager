//! What a `.vcs` file says about its shader besides the code: the switches and which of them need
//! each other, the variables, and where each variant keeps them.

use mm_core::kv3::{Block, Node, Value};

use crate::vcs::Input;
use crate::{Error, Result};

pub(crate) fn err<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Shader(m.into()))
}

/// Reading numbers and strings out of one KV3 object.
#[derive(Clone, Copy)]
pub(crate) struct Fields<'a> {
    pub kv: &'a Block,
    pub node: &'a Node,
}

impl<'a> Fields<'a> {
    pub fn list(&self, name: &str) -> Result<impl Iterator<Item = Fields<'a>> + use<'a>> {
        let kv = self.kv;
        match self.node.get(name) {
            Some(n) => Ok(n.items().iter().map(move |node| Fields { kv, node })),
            None => err(format!("no {name}")),
        }
    }

    pub fn child(&self, name: &str) -> Option<Fields<'a>> {
        self.node.get(name).map(|node| Fields { kv: self.kv, node })
    }

    pub fn number(&self, name: &str) -> Result<i64> {
        match self.node.get(name).and_then(|n| self.kv.number_of(n)) {
            Some(v) => Ok(v as i64),
            None => err(format!("no {name}")),
        }
    }

    /// The lowest byte of a whole number too long for a float to hold to the last bit.
    pub fn low_bits(&self, name: &str) -> Option<u8> {
        let node = self.node.get(name)?;
        match self.kv.detached(node).value {
            Value::Number { raw: Some(bytes), .. } => bytes.first().copied(),
            _ => self.kv.number_of(node).map(|v| v as u8),
        }
    }

    /// Empty where there is no such list.
    pub fn floats(&self, name: &str) -> Vec<f64> {
        self.node.get(name).map_or(Vec::new(), |n| n.items().iter().filter_map(|x| self.kv.number_of(x)).collect())
    }

    pub fn numbers(&self, name: &str) -> Vec<i64> {
        self.floats(name).into_iter().map(|v| v as i64).collect()
    }

    pub fn text(&self, name: &str) -> &'a str {
        self.node.get(name).and_then(Node::as_str).unwrap_or_default()
    }

    fn blob(&self, name: &str) -> Option<Vec<u8>> {
        match self.node.get(name)?.value {
            Value::Blob(i) => self.kv.blobs.get(i).filter(|b| !b.is_empty()).cloned(),
            _ => None,
        }
    }
}

/// One switch: its name, the values it was compiled for and its weight in the variant's number.
#[derive(Debug, Clone, PartialEq)]
pub struct Combo {
    pub name: String,
    pub min: i64,
    pub max: i64,
    pub weight: i64,
    /// The material's switch (`F_...`) that sets it, by place in the shader's feature list.
    pub feature: Option<usize>,
}

pub(crate) fn combos(root: Fields, name: &str) -> Result<Vec<Combo>> {
    root.list(name)?
        .map(|c| {
            Ok(Combo {
                name: c.text("m_szName").to_string(),
                min: c.number("m_nMin")?,
                max: c.number("m_nMax")?,
                weight: c.number("m_nComboIndexValue")?,
                feature: usize::try_from(c.number("m_iFeatureIndex")?).ok(),
            })
        })
        .collect()
}

/// The switches as the game would set them: `wanted` answers for each one, and the shader's own
/// rules turn off what does not go together.
pub(crate) fn switches<'a>(
    fixed: &'a [Combo],
    dynamic: &'a [Combo],
    rules: &[Rule],
    wanted: impl Fn(&Combo) -> i64,
) -> Vec<(&'a str, i64)> {
    let all = fixed.iter().chain(dynamic);
    let mut on: Vec<(&str, i64)> =
        all.map(|c| (c.name.as_str(), wanted(c).clamp(c.min, c.max.max(c.min)))).collect();
    settle(&mut on, rules);
    on
}

/// The number of the variant with these switches; one not named is at its lowest value.
pub(crate) fn number(combos: &[Combo], on: &[(&str, i64)]) -> i64 {
    let value = |c: &Combo| on.iter().find(|(n, _)| *n == c.name).map_or(c.min, |(_, v)| *v);
    combos.iter().map(|c| c.weight.saturating_mul(value(c))).fold(0, i64::saturating_add)
}

/// Where the variant with this number of its dynamic switches lies; the file lists the numbers only
/// when some are missing.
pub(crate) fn slot(listed: &[i64], number: i64) -> Option<usize> {
    if listed.is_empty() { usize::try_from(number).ok() } else { listed.iter().position(|&x| x == number) }
}

/// What the switches ask of each other.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    /// `switch` works only with `least` of these set, each to the value it names or, with None, to
    /// any but zero.
    Requires { switch: String, least: usize, needs: Vec<(String, Option<i64>)> },
    /// Of these, no more than `count` are on at once.
    AtMost { count: usize, of: Vec<String> },
}

pub(crate) fn rules(root: Fields, name: &str, fixed: &[Combo], dynamic: &[Combo]) -> Result<Vec<Rule>> {
    let mut out = Vec::new();
    for rule in root.list(name)? {
        let kinds: Vec<&str> = rule.list("m_argTypeArray")?.map(|f| f.node.as_str().unwrap_or_default()).collect();
        let values = rule.numbers("m_argValueArray");
        let mut args = Vec::new();
        for (k, at) in rule.numbers("m_argIndexArray").into_iter().enumerate() {
            let Ok(at) = usize::try_from(at) else { break };
            let combos = if kinds.get(k) == Some(&"VFX_RULE_TYPE_DYNAMIC") { dynamic } else { fixed };
            let Some(c) = combos.get(at) else { return err("a rule about a switch the shader does not have") };
            args.push((c.name.clone(), values.get(k).copied().filter(|v| *v >= 0)));
        }
        let count = rule.numbers("m_nExtraRuleData").first().map_or(1, |n| (*n).max(0) as usize);
        match rule.text("m_rule") {
            "VFX_RULE_REQUIRES" if !args.is_empty() => {
                let (switch, _) = args.remove(0);
                out.push(Rule::Requires { switch, least: count, needs: args });
            }
            "VFX_RULE_ALLOW_NUM" => out.push(Rule::AtMost { count, of: args.into_iter().map(|a| a.0).collect() }),
            _ => {}
        }
    }
    Ok(out)
}

/// Turns off what the rules do not allow. One switch off can take another with it, so this goes
/// round until nothing changes. Of too many at once the ones the rule names first stay; a handful
/// of the game's materials ask for that, and nobody has compared the choice with the game.
pub(crate) fn settle(on: &mut [(&str, i64)], rules: &[Rule]) {
    for _ in 0..=on.len() {
        let mut off: Vec<&str> = Vec::new();
        for rule in rules {
            let value = |name: &str| on.iter().find(|s| s.0 == name).map_or(0, |s| s.1);
            match rule {
                Rule::Requires { switch, least, needs } => {
                    if needs.iter().filter(|(n, v)| v.map_or(value(n) != 0, |v| value(n) == v)).count() < *least {
                        off.push(switch);
                    }
                }
                Rule::AtMost { count, of } => {
                    off.extend(of.iter().filter(|n| value(n) != 0).skip(*count).map(String::as_str));
                }
            }
        }
        let mut changed = false;
        for s in on.iter_mut().filter(|s| s.1 != 0 && off.contains(&s.0)) {
            s.1 = 0;
            changed = true;
        }
        if !changed {
            break;
        }
    }
}

/// Where a variable goes: the number the file gives its kind of register.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Register {
    Integer,
    Float,
    Texture,
    SamplerState,
    /// How the pixels go over those behind, see `states`.
    State,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub register: Register,
    /// How many numbers a constant has.
    pub components: usize,
    pub default: [f32; 4],
    /// The name the game's code supplies it by, empty for a parameter of the material.
    pub from_code: String,
    /// The program that works its value out, see `expression`.
    pub expression: Option<Vec<u8>>,
    /// For a texture, that it holds sRGB colour; for a sampler's state, which state it is.
    pub bits: u16,
}

/// The variable's value comes from the game's code, under `m_pSourceString`.
const FROM_CODE: i64 = 1;

pub(crate) fn variables(root: Fields) -> Result<Vec<Variable>> {
    root.list("m_variableDescriptionArray")?
        .map(|v| {
            let register = match v.number("m_registerType")? {
                1 => Register::Integer,
                3 => Register::Float,
                4 => Register::Texture,
                5 => Register::State,
                6 => Register::SamplerState,
                _ => Register::Other,
            };
            let mut default = [0.0; 4];
            let mut given = v.floats("m_flDefault");
            if given.is_empty() {
                given = v.floats("m_intDefault");
            }
            for (to, from) in default.iter_mut().zip(given) {
                *to = from as f32;
            }
            let from_code = v.number("m_sourceType")? == FROM_CODE;
            Ok(Variable {
                name: v.text("m_szName").to_string(),
                register,
                components: v.number("m_nRegisterElements")?.clamp(0, 64) as usize,
                default,
                from_code: if from_code { v.text("m_pSourceString").to_string() } else { String::new() },
                expression: v.blob("m_pCompiledExpression"),
                bits: v.number("m_nTypeSpecificBits")? as u16,
            })
        })
        .collect()
}

/// The lists of vertex fields the variants of a vertex shader take.
pub(crate) fn signatures(root: Fields) -> Vec<Vec<Input>> {
    let lists = root.node.get("m_vsInputSignatureArray").map_or(&[][..], |n| n.items());
    let input = |node| {
        let field = Fields { kv: root.kv, node };
        let index = field.number("m_nD3DSemanticIndex").unwrap_or(0);
        Input { semantic: field.text("m_pD3DSemanticName").to_string(), index: index as u32 }
    };
    lists.iter().map(|list| list.items().iter().map(input).collect()).collect()
}

/// A variable a variant uses, its descriptor set, and its place there: a float's number in the
/// constant buffer, or a slot. None for a parameter that only feeds an expression.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub variable: usize,
    pub set: u32,
    pub at: Option<u16>,
}

impl Place {
    pub(crate) fn unpack(packed: i64) -> Place {
        let packed = packed as u32;
        let at = packed as u16;
        Place { variable: (packed >> 16 & 0xfff) as usize, set: packed >> 28, at: (at != u16::MAX).then_some(at) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_a_variable_a_set_and_a_slot() {
        assert_eq!(Place::unpack(0x1063_0004), Place { variable: 99, set: 1, at: Some(4) });
        assert_eq!(Place::unpack(0x006b_ffff), Place { variable: 107, set: 0, at: None });
    }

    #[test]
    fn a_switch_off_takes_those_that_need_it() {
        let needs = |a: &str, b: &str| Rule::Requires { switch: a.into(), least: 1, needs: vec![(b.into(), None)] };
        let rules = [
            needs("MASK", "CUBE"),
            needs("CUBE", "QUALITY"),
            Rule::AtMost { count: 1, of: vec!["BLEND".into(), "TEST".into()] },
        ];
        let mut on = [("MASK", 1), ("CUBE", 2), ("QUALITY", 0), ("TEST", 1), ("BLEND", 1)];
        settle(&mut on, &rules);
        assert_eq!(on.map(|s| s.1), [0, 0, 0, 0, 1]);
    }

    #[test]
    fn a_switch_stays_with_as_many_of_its_needs_as_the_rule_asks() {
        let needs = vec![("FORWARD".to_string(), None), ("VIEW".to_string(), None)];
        for (least, left) in [(1, 1), (2, 0)] {
            let mut on = [("SHADOWS", 1), ("FORWARD", 1), ("VIEW", 0)];
            settle(&mut on, &[Rule::Requires { switch: "SHADOWS".into(), least, needs: needs.clone() }]);
            assert_eq!(on[0].1, left);
        }
    }
}
