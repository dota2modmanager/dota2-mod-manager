//! The pick audit's judgments, each on the facts of models (facts.rs) and nothing else, so a test
//! can give them made-up ones. Every failure has a kind, and the report ranks kinds by how many
//! picks they break and how badly.

use super::facts::{last_choice, shown_choice, ModelFacts};

/// Each kind of failure: how much it weighs in the ranking (3 the worst), and what it means in the game.
pub const KINDS: [(&str, u32, &str); 16] = [
    ("build-error", 3, "the build refused the pick: nothing of it reaches the game"),
    ("missing", 3, "nothing at the pick's stock path: the game draws its own stock item"),
    ("stock", 3, "the game's own stock model at the pick's stock path: the pick does not show"),
    ("base-stock", 3, "an arcana base's file at the pick's stock path is the stock item compiled again: the pick shows as the stock item"),
    ("base-empty", 3, "an arcana base's file at the pick's stock path draws nothing: the pick is invisible"),
    ("other", 3, "another model than the pick's at its stock path"),
    ("unresolved-mesh", 3, "a model names a mesh no pak has: the game draws its ERROR model"),
    ("unresolved-material", 2, "a model names a material no pak has: drawn with the error material"),
    ("unresolved-texture", 2, "a material names a texture no pak has: drawn black or checkered"),
    ("unresolved-other", 1, "a model names another file no pak has (animations, physics, effects)"),
    ("animation", 3, "a model plays another activity than the stock one under the same number: on Valve's servers the hero plays the wrong animation"),
    ("arcana-group", 2, "a model's \"arcana\" body group shows another choice than the worn arcana's level: the piece is invisible or in the other style"),
    ("style-skin", 2, "the model does not wear the material set its style asks for: the pick shows in another colour"),
    ("base-unsure", 1, "an arcana base's file at the pick's stock path names neither the pick's materials nor the stock ones: needs a look in game"),
    ("audit-error", 1, "the audit could not check the pick: a bug of the audit, not of the build"),
    ("unplaced", 1, "without the table, a model with no stock path that did not go into the body: the window already says so"),
];

/// A kind's weight and meaning.
pub fn kind(name: &str) -> (u32, &'static str) {
    KINDS.iter().find(|(k, _, _)| *k == name).map_or((1, ""), |(_, weight, means)| (*weight, means))
}

/// Ok with what the check saw, or the failure's kind and what it saw.
pub type Verdict = Result<&'static str, (&'static str, String)>;

fn overlap(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| b.contains(x))
}
fn all_in(a: &[String], b: &[String]) -> bool {
    a.iter().all(|x| b.contains(x))
}
fn listed(a: &[String], or: &str) -> String {
    if a.is_empty() { or.into() } else { a.join(", ") }
}

/// Who is at a pick's own stock path.
pub struct OwnPath<'a> {
    /// the built file there
    pub x: Option<&'a ModelFacts>,
    /// the models the pick may wear there: its own in its style, the refit another pick makes of it
    pub want: Vec<&'a ModelFacts>,
    /// the game's own file there
    pub stock: Option<&'a ModelFacts>,
    /// an arcana base's file there
    pub base: Option<&'a ModelFacts>,
    /// that base's body, which some bases carry the parts in (Windranger's, Spectre's)
    pub body: Option<&'a ModelFacts>,
    /// the textures a model's materials name, as the built pak reads them
    pub textures: &'a dyn Fn(&ModelFacts) -> Vec<String>,
}

pub fn judge_own_path(o: &OwnPath) -> Verdict {
    let Some(x) = o.x else { return Err(("missing", "no file".into())) };
    let names: Vec<&str> = o.want.iter().map(|w| w.name.as_str()).filter(|n| !n.is_empty()).collect();
    if !x.name.is_empty() && names.contains(&x.name.as_str()) {
        return Ok("own");
    }
    // a base compiled at the stock path names that path, as the game's own file does: its file is
    // told from the game's by being the base's
    if o.base.is_some_and(|b| x.name == b.name || x.refs == b.refs) {
        return judge_base(x, o);
    }
    if o.stock.is_some_and(|s| x.name == s.name) {
        return Err(("stock", format!("{} ({})", x.name, listed(&x.materials, "no materials"))));
    }
    let what = if x.name.is_empty() { "a model without a name" } else { &x.name };
    let own = if names.is_empty() { "its own".to_string() } else { names.join(" or ") };
    Err(("other", format!("{what} where {own} should be")))
}

/// A base's file at a part's path: the part compiled again, or the stock item compiled again, or
/// nothing at all, which is right where the base's body carries the part. What says "the part" is
/// what the part names and the stock item does not: its materials, its meshes' names, its
/// materials' textures. A texture both name (a default mask, a shared detail map) says nothing, and
/// Planetfall's stock bracers passed for its arms on one.
pub fn judge_base(x: &ModelFacts, o: &OwnPath) -> Verdict {
    let own = |list: Vec<String>, stock: &[String]| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for v in list {
            if !stock.contains(&v) && !v.starts_with("materials/default/") && !out.contains(&v) {
                out.push(v);
            }
        }
        out
    };
    let (stock_materials, stock_parts) = o.stock.map_or((&[][..], &[][..]), |s| (&s.materials[..], &s.parts[..]));
    let wanted = own(o.want.iter().flat_map(|w| w.materials.clone()).collect(), stock_materials);
    if x.materials.is_empty() && o.want.iter().all(|w| w.materials.is_empty()) {
        return Ok("base-part");
    }
    if x.materials.is_empty() && o.body.is_some_and(|b| overlap(&b.materials, &wanted)) {
        return Ok("base-body");
    }
    if overlap(&x.materials, &wanted)
        || overlap(&x.parts, &own(o.want.iter().flat_map(|w| w.parts.clone()).collect(), stock_parts))
    {
        return Ok("base-part");
    }
    let textures = (o.textures)(x);
    let stock_textures = o.stock.map(|s| (o.textures)(s)).unwrap_or_default();
    if overlap(&textures, &own(o.want.iter().flat_map(|w| (o.textures)(w)).collect(), &stock_textures)) {
        return Ok("base-part");
    }
    let looks_stock = (!x.materials.is_empty() && all_in(&x.materials, stock_materials) && all_in(&textures, &stock_textures))
        || (!x.parts.is_empty() && !stock_parts.is_empty() && all_in(&x.parts, stock_parts));
    let part = listed(&wanted, "-");
    if looks_stock {
        let names = listed(&x.materials, &x.parts.join(", "));
        return Err(("base-stock", format!("names {names}, the stock item's; the part names {part}")));
    }
    if x.materials.is_empty() {
        return Err(("base-empty", "names no material".into()));
    }
    Err(("base-unsure", format!("names {}; the part names {part}", x.materials.join(", "))))
}

/// What a reference is, for the kind of failure a missing one makes.
fn ref_kind(r: &str) -> &'static str {
    match r.rsplit_once('.').map(|(_, ext)| ext) {
        Some("vmesh") => "unresolved-mesh",
        Some("vmat") => "unresolved-material",
        Some("vtex") => "unresolved-texture",
        _ => "unresolved-other",
    }
}

/// The files a model names that neither the built pak nor the game has, and the textures its
/// materials from the built pak name. A file the game's own copy of the model misses as well, and a
/// texture a material of the game's own misses, are Valve's, not the build's, and are left out.
/// `has`: whether a compiled path is in the built pak or the game; `in_pak`: in the built pak;
/// `material_refs`: the files a material names as the built pak has it.
pub fn unresolved(
    facts: &ModelFacts,
    has: &dyn Fn(&str) -> bool,
    in_pak: &dyn Fn(&str) -> bool,
    material_refs: &dyn Fn(&str) -> Vec<String>,
    original: Option<&ModelFacts>,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for r in &facts.refs {
        let file = format!("{r}_c");
        if !has(&file) {
            if !original.is_some_and(|o| o.refs.contains(r)) {
                out.push((ref_kind(r), r.clone()));
            }
        } else if r.ends_with(".vmat") && in_pak(&file) {
            for t in material_refs(r) {
                if !has(&format!("{t}_c")) {
                    out.push((ref_kind(&t), format!("{t} (in {r})")));
                }
            }
        }
    }
    out
}

/// Whether a model wears material set `skin` by default, as a pick without the table has to: the
/// game draws a wearable in its set 0 when the table does not say otherwise. `want`: the item's
/// model as the game has it. A second model carried inside adds its materials after the set's own,
/// every set's of them: what it draws says whether it is in the set.
pub fn judge_skin(x: &ModelFacts, want: &ModelFacts, skin: u64) -> Verdict {
    let asked = usize::try_from(skin).ok().filter(|s| *s > 0).and_then(|s| want.groups.get(s));
    let Some(asked) = asked else { return Ok("skin") };
    let first = x.groups.first().map_or(&[][..], Vec::as_slice);
    // the set's materials replace set 0's by place; a mesh still drawing one it replaces is in set 0
    let plain = want.groups.first().map_or(&[][..], Vec::as_slice);
    let replaced = |m: &String| {
        let at = |(i, p): (usize, &String)| p == m && asked.get(i).is_some_and(|a| !a.is_empty() && a != m);
        !asked.contains(m) && plain.iter().enumerate().any(at)
    };
    if first.starts_with(asked) && !x.drawn.iter().any(replaced) {
        return Ok("skin");
    }
    Err(("style-skin", format!("set {skin} asks for {}; set 0 has {}", asked.join(", "), listed(first, "-"))))
}

/// Whether a model plays, under each number the stock one gives an activity, that same activity:
/// Valve's server knows only the stock model and sends the number. A sequence an item's own motion
/// took the activity from is right when it shows that motion. Only for what walks: the server does
/// not animate a wearable.
pub fn judge_animations(x: &ModelFacts, stock: &ModelFacts) -> Verdict {
    if !stock.plays.iter().any(|(act, _)| act == "act_dota_run") {
        return Ok("not a unit");
    }
    let mut off: Vec<String> = Vec::new();
    let all = stock.plays.iter().enumerate().filter(|(_, (act, _))| !act.is_empty());
    for (at, (act, _)) in all.clone() {
        match x.plays.get(at) {
            Some((own, _)) if own == act => {}
            Some((own, shows)) if own.is_empty() && x.plays.iter().any(|(a, s)| a == act && s == shows) => {}
            Some((own, _)) => off.push(format!("{at} {act} is {}", if own.is_empty() { "no activity" } else { own })),
            None => off.push(format!("{at} {act} is missing")),
        }
    }
    if off.is_empty() {
        return Ok("numbered");
    }
    Err(("animation", format!("{} of {}: {}", off.len(), all.count(), off[..off.len().min(3)].join(", "))))
}

/// Whether a model with an "arcana" body group shows the choice the worn arcana's level makes: a
/// level past the model's last choice is its last. Without the item table nothing sets the group, so
/// the default has to be that choice.
pub fn judge_arcana_group(x: &ModelFacts, level: i64) -> Verdict {
    let Some(shown) = shown_choice(x, "arcana") else { return Ok("group") };
    let want = level.min(last_choice(x, "arcana"));
    if shown == want {
        return Ok("group");
    }
    let part = |c: i64| {
        let found = x.choices.iter().find(|y| y.group == "arcana" && y.choice == c).map(|y| y.part.as_str());
        found.filter(|p| !p.is_empty()).unwrap_or("nothing")
    };
    let detail = format!("shows arcana @{shown} ({}); level {level} wants @{want} ({})", part(shown), part(want));
    Err(("arcana-group", detail))
}
