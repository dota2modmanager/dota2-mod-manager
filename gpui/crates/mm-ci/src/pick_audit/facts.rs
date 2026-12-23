//! What a compiled model says about itself, for the pick audit: the name it was compiled under, the
//! files it names, its body groups and the choice of each it shows by default, its material sets,
//! and the materials its own meshes draw with.
//!
//! The name is what tells a pick's model at a stock path: the builder copies the item's file there
//! byte for byte, or with its skin, effects or body groups changed, and none of that touches the
//! name. A base compiled at the stock path carries the stock path as its name, like the game's own
//! file, so for those the materials and the parts' names have to say what it is.

use mm_core::kv3::{self, Node, Value};
use mm_core::{js, resource};

/// A body group's choice, and the part it draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub group: String,
    pub choice: i64,
    pub part: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelFacts {
    pub name: String,
    pub refs: Vec<String>,
    pub materials: Vec<String>,
    pub choices: Vec<Choice>,
    pub shown: Vec<Choice>,
    /// each material set's materials
    pub groups: Vec<Vec<String>>,
    pub drawn: Vec<String>,
    pub parts: Vec<String>,
    /// why the file could not be read; it keeps the files it names
    pub error: Option<String>,
}

fn text(n: Option<&Node>) -> String {
    n.and_then(Node::as_str).unwrap_or("").to_lowercase()
}
fn items(n: Option<&Node>) -> &[Node] {
    n.map_or(&[], Node::items)
}

/// "default_@0_#&totem_model": choice 0 of group "default", drawing the part totem_model.
fn choice_of(s: &str) -> Choice {
    for (at, _) in s.match_indices("_@").filter(|(at, _)| *at > 0) {
        if let Some((n, part)) = s[at + 2..].split_once("_#&") {
            if let Ok(choice) = n.parse() {
                return Choice { group: s[..at].into(), choice, part: part.into() };
            }
        }
    }
    Choice { group: s.into(), choice: 0, part: String::new() }
}

/// A part that draws nothing says nothing about whose model it is.
fn is_blank(part: &str) -> bool {
    matches!(part, "" | "dummy" | "_dummy" | "empty" | "empty_copy" | "null") || part.starts_with("invisible")
}

/// Every m_material string under a node: the draw calls of a mesh.
fn draw_materials(n: &Node, out: &mut Vec<String>) {
    match &n.value {
        Value::Object(m) => {
            for (k, v) in m.iter() {
                match v.as_str() {
                    Some(s) if k == "m_material" => {
                        let s = s.to_lowercase();
                        if !out.contains(&s) {
                            out.push(s);
                        }
                    }
                    _ => draw_materials(v, out),
                }
            }
        }
        Value::Array { items, .. } => items.iter().for_each(|v| draw_materials(v, out)),
        _ => {}
    }
}

pub fn model_facts(buf: &[u8]) -> ModelFacts {
    // a file without a readable RERL names nothing
    let refs: Vec<String> = resource::references(buf).unwrap_or_default().iter().map(|r| r.to_lowercase()).collect();
    let materials = refs.iter().filter(|r| r.ends_with(".vmat")).cloned().collect();
    let mut facts = ModelFacts { refs, materials, ..Default::default() };
    let kv = resource::data(buf, "DATA", 0).map_err(|e| e.to_string()).and_then(|d| kv3::read(d).map_err(|e| e.to_string()));
    let kv = match kv {
        Ok(kv) => kv,
        Err(e) => {
            facts.error = Some(e);
            return facts;
        }
    };
    facts.name = text(kv.root.get("m_name"));
    facts.choices = items(kv.root.get("m_meshGroups")).iter().map(|n| choice_of(&text(Some(n)))).collect();
    if let Some(held) = kv.root.get("m_nDefaultMeshGroupMask").and_then(|n| kv.number_of(n)) {
        let mask = if held < 0.0 { held as i64 as u64 } else { js::round(held) as u64 };
        let on = |bit: usize| bit < 64 && mask >> bit & 1 == 1;
        facts.shown = facts.choices.iter().enumerate().filter(|(bit, _)| on(*bit)).map(|(_, c)| c.clone()).collect();
    }
    facts.groups = items(kv.root.get("m_materialGroups"))
        .iter()
        .map(|g| items(g.get("m_materials")).iter().map(|x| text(Some(x))).collect())
        .collect();
    let meshes = resource::blocks(buf).map_or(0, |b| b.iter().filter(|b| b.name == "MDAT").count());
    for k in 0..meshes {
        // a mesh of the older binary kind is not read
        if let Some(mesh) = resource::data(buf, "MDAT", k).ok().and_then(|d| kv3::read(d).ok()) {
            draw_materials(&mesh.root, &mut facts.drawn);
        }
    }
    for c in &facts.choices {
        if !is_blank(&c.part) && !facts.parts.contains(&c.part) {
            facts.parts.push(c.part.clone());
        }
    }
    facts
}

/// The choice of a body group a model shows by default, None when it has no such group, -1 when it
/// shows none of it. With more than one shown (a mask this did not expect), the lowest.
pub fn shown_choice(facts: &ModelFacts, group: &str) -> Option<i64> {
    facts.choices.iter().any(|c| c.group == group).then(|| {
        facts.shown.iter().filter(|c| c.group == group).map(|c| c.choice).min().unwrap_or(-1)
    })
}

/// The highest choice a model has for a body group, -1 for none.
pub fn last_choice(facts: &ModelFacts, group: &str) -> i64 {
    facts.choices.iter().filter(|c| c.group == group).map(|c| c.choice).max().unwrap_or(-1)
}
