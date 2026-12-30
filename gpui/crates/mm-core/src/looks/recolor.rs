//! An item's effects in a colour of the user's choosing, built from the game's own files
//! (the sets are data/recolor-sets.json).
//!
//! The game passes a gem's colour to the hero's particles through control point 15 and to its
//! materials as `$GemColor`. Neither can be set from a mod, so the mod changes what the files do
//! with the gem's colour instead:
//! - a particle that takes its colour from control point 15 scales it, channel by channel, into a
//!   range (`m_vOutputMax`); the range is scaled again by chosen / gem;
//! - a material reads `exists($GemColor) ? $GemColor : <its own colour>`; the read becomes the
//!   chosen colour (material.rs) and the other branch stays;
//! - a particle only the item uses, with colours written in it and no gem tint, has those colours
//!   moved to the chosen one, keeping their brightness and saturation scaled by the chosen colour's.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::kv3::{self, Block, Cell, Element, Node, Value};
use crate::material;
use crate::resource;
use crate::vpk::{self, Index};

/// A colour as three whole numbers 0-255.
pub type Rgb = [f64; 3];

/// What can be recoloured, by path prefix in pak01, and the colour of the gem the item comes with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecolorSet {
    pub name: String,
    pub gem: Rgb,
    pub own: Vec<String>,
    pub shared: Vec<String>,
    pub materials: Vec<String>,
    #[serde(default)]
    pub abilities: Vec<String>,
    #[serde(default)]
    pub bake: bool,
}

/// Math.round: halves go up, toward positive infinity.
fn round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// A member name that holds a colour (/^m_(?!b)\w*(Colou?r|Tint)\w*$/i). Not
/// m_bSaturateColorPreAlphaBlend: that one is a switch.
fn is_color_key(key: &str) -> bool {
    let k = key.as_bytes();
    if k.len() < 2 || !k[..2].eq_ignore_ascii_case(b"m_") || k.get(2).is_some_and(|c| *c == b'b' || *c == b'B') {
        return false;
    }
    let rest = &key[2..];
    if !rest.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return false;
    }
    let lower = rest.to_ascii_lowercase();
    lower.contains("color") || lower.contains("colour") || lower.contains("tint")
}

/// The colours a particle starts from, which a gem's tint replaces or scales.
fn is_initial(key: &str) -> bool {
    matches!(key, "m_ConstantColor" | "m_ColorMin" | "m_ColorMax")
}

fn to_hsv([r, g, b]: Rgb) -> [f64; 3] {
    let max = r.max(g).max(b) / 255.0;
    let min = r.min(g).min(b) / 255.0;
    let d = max - min;
    let mut h = 0.0;
    if d != 0.0 {
        h = if max == r / 255.0 {
            ((g - b) / 255.0 / d) % 6.0
        } else if max == g / 255.0 {
            (b - r) / 255.0 / d + 2.0
        } else {
            (r - g) / 255.0 / d + 4.0
        };
        h = (h * 60.0 + 360.0) % 360.0;
    }
    [h, if max != 0.0 { d / max } else { 0.0 }, max]
}

fn from_hsv([h, s, v]: [f64; 3]) -> Rgb {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let [r, g, b] = if h < 60.0 {
        [c, x, 0.0]
    } else if h < 120.0 {
        [x, c, 0.0]
    } else if h < 180.0 {
        [0.0, c, x]
    } else if h < 240.0 {
        [0.0, x, c]
    } else if h < 300.0 {
        [x, 0.0, c]
    } else {
        [c, 0.0, x]
    };
    [r, g, b].map(|n| round((n + m) * 255.0))
}

/// One colour moved to the chosen one. A colour with almost no saturation has no hue to move and
/// is left alone; anything else takes the target's hue, with saturation and brightness scaled by
/// it. With `from`, the colour the file was made in, it moves as far as `from` would to the target.
pub fn shade(color: Rgb, target: Rgb, from: Option<Rgb>) -> Rgb {
    let [h, s, v] = to_hsv(color);
    if s < 0.1 {
        return color;
    }
    let [th, ts, tv] = to_hsv(target);
    let Some(from) = from else { return from_hsv([th, (s * ts).min(1.0), (v * tv).min(1.0)]) };
    let [fh, fs, fv] = to_hsv(from);
    from_hsv([
        (h + th - fh + 360.0) % 360.0,
        (s * if fs != 0.0 { ts / fs } else { 1.0 }).min(1.0),
        (v * if fv != 0.0 { tv / fv } else { 1.0 }).min(1.0),
    ])
}

/// A gem tint in a particle: its range, whether it scales the colour or replaces it, and when it
/// runs (0: an initializer, as a particle is born; 1: an operator, every frame after).
struct Tint {
    hi: Option<Vec<Node>>,
    lo: Option<Vec<Node>>,
    from: Option<Vec<Node>>,
    scale: bool,
    stage: u8,
}

fn num(kv: &Block, n: &Node) -> f64 {
    // numberOf in formats/kv3.rs: its bytes, or its type
    match &n.value {
        Value::Number { cell: Some(c), .. } => kv.read_cell(*c),
        Value::Number { ty, .. } => {
            if matches!(ty, 16 | 18 | 27) {
                1.0
            } else {
                0.0
            }
        }
        _ => f64::NAN,
    }
}

/// What an operator of a particle is as a gem tint: it writes control point 15, where the game puts
/// a gem's colour, into the particle's.
fn tint_of(kv: &Block, m: &IndexMap<String, Node>) -> Option<Tint> {
    let vector = |k: &str| {
        let items = m.get(k)?.items();
        (items.len() >= 3 && items.iter().all(|x| matches!(x.value, Value::Number { .. }))).then(|| items.to_vec())
    };
    let is_num = |n: Option<&Node>, want: f64| {
        n.is_some_and(|n| matches!(n.value, Value::Number { .. }) && num(kv, n) == want)
    };
    let cls = m.get("_class").and_then(Node::as_str)?;
    let point = match cls {
        "C_INIT_RemapCPtoVector" | "C_OP_RemapCPtoVector" => is_num(m.get("m_nCPInput"), 15.0),
        // how Valve writes the same since: Rictus Ripper, half of the Techies arcana
        "C_INIT_RemapTransformToVector" | "C_OP_RemapTransformToVector" => {
            is_num(m.get("m_TransformInput").and_then(|t| t.get("m_nControlPoint")), 15.0)
        }
        _ => false,
    };
    (point && is_num(m.get("m_nFieldOutput"), 6.0)).then(|| Tint {
        hi: vector("m_vOutputMax"),
        lo: vector("m_vOutputMin"),
        from: vector("m_vInputMin"),
        scale: m.get("m_nSetMethod").and_then(Node::as_str) == Some("PARTICLE_SET_SCALE_INITIAL_VALUE"),
        stage: if cls.starts_with("C_INIT_") { 0 } else { 1 },
    })
}

/// The gem tints of a particle.
fn gem_tints(kv: &Block) -> Vec<Tint> {
    fn visit(kv: &Block, node: &Node, out: &mut Vec<Tint>) {
        match &node.value {
            Value::Array { items, .. } => items.iter().for_each(|x| visit(kv, x, out)),
            Value::Object(m) => {
                out.extend(tint_of(kv, m));
                m.values().for_each(|x| visit(kv, x, out));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    visit(kv, &kv.root, &mut out);
    out
}

/// A tint's range, channel by channel: what a full channel of the gem comes out as (None: cannot be read).
fn range(kv: &Block, t: &Tint) -> Option<[f64; 3]> {
    let hi = t.hi.as_ref()?;
    if t.from.as_ref().is_some_and(|f| f.iter().any(|x| num(kv, x) != 0.0)) {
        return None;
    }
    Some([0, 1, 2].map(|c| num(kv, &hi[c]) - t.lo.as_ref().map_or(0.0, |lo| num(kv, &lo[c]))))
}

/// How many were changed, and how many could not be (no bytes to write to).
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct Count {
    pub changed: usize,
    pub skipped: usize,
}

/// Make the gem's tint give the chosen colour whatever gem the player has: both ends of its range
/// become that colour. Scaled by chosen / gem, a channel the gem has none of stayed at none (the
/// Techies arcana's gem has no blue, so a pink one came out peach), and another gem than the one the
/// set names blended with the chosen colour.
fn retarget(kv: &mut Block, target: Rgb) -> Count {
    fn visit(kv: &Block, node: &mut Node, target: Rgb, n: &mut Count) {
        match &mut node.value {
            Value::Array { items, .. } => items.iter_mut().for_each(|x| visit(kv, x, target, n)),
            Value::Object(m) => {
                if let Some(t) = tint_of(kv, m) {
                    if let Some(span) = range(kv, &t) {
                        let colour = [0, 1, 2].map(|c| t.lo.as_ref().map_or(0.0, |lo| num(kv, &lo[c])) + span[c] * target[c] / 255.0);
                        for end in ["m_vOutputMin", "m_vOutputMax"] {
                            m.insert(end.into(), vector_node(colour));
                        }
                        n.changed += 1;
                    } else {
                        n.skipped += 1;
                    }
                }
                m.values_mut().for_each(|x| visit(kv, x, target, n));
            }
            _ => {}
        }
    }
    let mut n = Count::default();
    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Object(IndexMap::new().into())));
    visit(kv, &mut root, target, &mut n);
    kv.root = root;
    n
}

/// Three numbers as the game's own files write a vector.
fn vector_node(v: [f64; 3]) -> Node {
    let number = |x: f64| Value::Number { ty: 5, cell: None, type_at: None, raw: Some(x.to_le_bytes().to_vec().into()) };
    let items = v.into_iter().map(|x| Node::new(number(x))).collect();
    Node::new(Value::Array { items, element: Some(Element { ty: 5, flag: 0 }), ty: 10 })
}

/// A colour brought into 0..255 with its hue kept: a channel over 255 takes the others down with it.
fn fit(rgb: [f64; 3]) -> [f64; 3] {
    let over = rgb.iter().fold(255.0f64, |a, b| a.max(*b)) / 255.0;
    rgb.map(|n| round(n / over).max(0.0))
}

/// The arrays of whole numbers under a key `want` takes, three or four long, each with its cells.
fn color_arrays(kv: &Block, want: impl Fn(&str) -> bool) -> Vec<(String, Vec<Option<Cell>>)> {
    kv.arrays
        .iter()
        .filter(|a| want(&a.key) && (a.cells.len() == 3 || a.cells.len() == 4))
        .map(|a| (a.key.clone(), a.cells.clone()))
        .collect()
}

/// For a hero with no gem: write into the colours a particle starts from what the gem's tints
/// would have made of them in the chosen colour, the tints run as the game runs them.
fn bake_tint(kv: &mut Block, tints: &[Tint], target: Rgb) -> Result<Count, String> {
    let mut ordered: Vec<&Tint> = tints.iter().collect();
    ordered.sort_by_key(|t| t.stage);
    let spans: Option<Vec<[f64; 3]>> = ordered.iter().map(|t| range(kv, t)).collect();
    let Some(spans) = spans else { return Ok(Count { changed: 0, skipped: 1 }) };
    let mut n = Count::default();
    for (_, cells) in color_arrays(kv, is_initial) {
        if cells.iter().any(|c| c.is_some_and(|c| c.float)) {
            continue;
        }
        let Some(cells) = cells.into_iter().collect::<Option<Vec<Cell>>>() else {
            n.skipped += 1;
            continue;
        };
        let mut rgb = [0, 1, 2].map(|c| kv.read_cell(cells[c]));
        for (t, span) in ordered.iter().zip(&spans) {
            rgb = [0, 1, 2].map(|c| target[c] * span[c] * if t.scale { rgb[c] / 255.0 } else { 1.0 });
        }
        for (c, v) in fit(rgb).into_iter().enumerate() {
            kv.write_cell(cells[c], v).map_err(|e| e.to_string())?;
        }
        n.changed += 1;
    }
    Ok(n)
}

/// The colours written in a particle moved to the chosen one (but the initial ones, with
/// `skip_initial`); `skipped` counts those with no room.
pub fn shade_colors(kv: &mut Block, target: Rgb, skip_initial: bool, from: Option<Rgb>) -> Result<Count, String> {
    let mut n = Count::default();
    for (_, cells) in color_arrays(kv, |k| is_color_key(k) && !(skip_initial && is_initial(k))) {
        if cells.iter().any(|c| c.is_some_and(|c| c.float)) {
            continue; // a colour is whole numbers; floats here are scales
        }
        // a zero written as "zero" has no bytes to change; recolouring the other channels alone
        // would give a hue nobody chose
        let Some(cells) = cells.into_iter().collect::<Option<Vec<Cell>>>() else {
            n.skipped += 1;
            continue;
        };
        let rgb = [0, 1, 2].map(|c| kv.read_cell(cells[c]));
        if rgb.iter().any(|v| *v < 0.0 || *v > 255.0) {
            continue;
        }
        let next = shade(rgb, target, from);
        if next == rgb {
            continue;
        }
        for (c, v) in next.into_iter().enumerate() {
            kv.write_cell(cells[c], v).map_err(|e| e.to_string())?;
        }
        n.changed += 1;
    }
    Ok(n)
}

fn read_data(file: &[u8]) -> Result<Block, String> {
    kv3::read(resource::data_block(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn with_data(file: &[u8], kv: &mut Block) -> Result<Vec<u8>, String> {
    let next = kv.encode().map_err(|e| e.to_string())?;
    resource::replace(file, "DATA", 0, &next).map_err(|e| e.to_string())
}

/// A particle drawn with a MOD2X renderer multiplies what is under it by twice its colour, so a
/// channel near zero there wipes that channel off the ground. Every channel of its colours is
/// lifted to at least `share` of the strongest; particles drawn any other way come back as they were.
pub fn lift_for_mod2x(file: &[u8], share: f64) -> Result<(Vec<u8>, usize), String> {
    let mut kv = read_data(file)?;
    if !kv.strings.iter().any(|s| s.contains("BLEND_MODE_MOD2X")) {
        return Ok((file.to_vec(), 0));
    }
    let mut changed = 0;
    for (_, cells) in color_arrays(&kv, is_color_key) {
        let Some(cells) = cells.into_iter().collect::<Option<Vec<Cell>>>().filter(|c| c.iter().all(|c| !c.float))
        else {
            continue;
        };
        let rgb = [0, 1, 2].map(|c| kv.read_cell(cells[c]));
        let floor = round(rgb.iter().fold(f64::NEG_INFINITY, |a, b| a.max(*b)) * share);
        if rgb.iter().all(|v| *v >= floor) {
            continue;
        }
        for (c, v) in rgb.into_iter().enumerate() {
            if v < floor {
                kv.write_cell(cells[c], floor).map_err(|e| e.to_string())?;
            }
        }
        changed += 1;
    }
    Ok((if changed > 0 { with_data(file, &mut kv)? } else { file.to_vec() }, changed))
}

/// Sprites whose picture is coloured itself, each with the game's white one cut into the same frames
/// and the colour it has: a tint over such a picture can only darken it.
const WHITE_TWINS: [(&str, &str, Rgb); 3] = [
    ("materials/particle/impact/fleks_ember.vtex", "materials/particle/impact/fleks.vtex", [235.0, 130.0, 20.0]),
    (
        "materials/particle/particle_flares/aircraft_yellow.vtex",
        "materials/particle/particle_flares/aircraft_white.vtex",
        [255.0, 145.0, 0.0],
    ),
    (
        "materials/particle/particle_flares/aircraft_red.vtex",
        "materials/particle/particle_flares/aircraft_white.vtex",
        [255.0, 30.0, 0.0],
    ),
];

/// A particle drawn with a coloured picture, drawn with its white twin instead: the embers off the
/// pipes of Techies' cart stayed orange, having no colour written in to move. One with no colour
/// takes the picture's own, moved to the chosen one; None for a particle this is not about.
fn whiten(file: &[u8], recoloured: bool, target: Rgb, from: Option<Rgb>) -> Result<Option<Vec<u8>>, String> {
    let names = resource::references(file).map_err(|e| e.to_string())?;
    let Some((_, _, own)) = WHITE_TWINS.iter().find(|(old, ..)| names.iter().any(|n| n == old)) else { return Ok(None) };
    let mut out = file.to_vec();
    if !recoloured {
        let mut kv = read_data(file)?;
        if !color_arrays(&kv, is_color_key).is_empty() {
            return Ok(None); // its colours were left alone, so is its picture
        }
        let Value::Object(root) = &mut kv.root.value else { return Ok(None) };
        root.insert("m_ConstantColor".into(), color_node(shade(*own, target, from)));
        let data = kv3::write(&kv).map_err(|e| e.to_string())?;
        out = resource::replace(&out, "DATA", 0, &data).map_err(|e| e.to_string())?;
    }
    let twin = |n: &str| WHITE_TWINS.iter().find(|(old, ..)| *old == n).map(|(_, new, _)| new.to_string());
    Ok(Some(resource::renamed(&out, &twin)))
}

/// A colour as the game's own files write one: four whole numbers, the last one the opacity.
fn color_node(rgb: Rgb) -> Node {
    let number = |c: f64| Value::Number { ty: 11, cell: None, type_at: None, raw: Some((c as i32).to_le_bytes().to_vec().into()) };
    let items = rgb.into_iter().chain([255.0]).map(|c| Node::new(number(c))).collect();
    Node::new(Value::Array { items, element: Some(Element { ty: 11, flag: 0 }), ty: 10 })
}

/// How a particle takes the chosen colour (recolor_resource).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Options {
    /// the gem's tint makes the chosen colour, whatever the gem
    pub gem: bool,
    /// a particle the gem does not tint has its written colours moved (true when not given)
    pub own: Option<bool>,
    /// for a hero who has no gem: what the tint would have given is written in
    pub bake: bool,
    /// the written colours move as far as this would (shade)
    pub from: Option<Rgb>,
}

/// One compiled particle in the chosen colour, with how many colours changed and could not.
pub fn recolor_resource(file: &[u8], target: Rgb, o: &Options) -> Result<(Vec<u8>, Count), String> {
    let mut kv = read_data(file)?;
    let own = o.own.unwrap_or(true);
    let tints = gem_tints(&kv);
    let baked = if o.bake && !tints.is_empty() { bake_tint(&mut kv, &tints, target)? } else { Count::default() };
    let written = if o.bake && !tints.is_empty() {
        shade_colors(&mut kv, target, true, o.from)?
    } else if own && (o.bake || !o.gem || tints.iter().all(|t| range(&kv, t).is_none())) {
        shade_colors(&mut kv, target, false, o.from)?
    } else {
        Count::default()
    };
    // last: it puts numbers of its own into the tree, which only a block written anew has
    let tint = if o.gem { retarget(&mut kv, target) } else { Count::default() };
    let n = Count {
        changed: baked.changed + tint.changed + written.changed,
        skipped: baked.skipped + tint.skipped + written.skipped,
    };
    let out = if tint.changed > 0 {
        let data = kv3::write(&kv).map_err(|e| e.to_string())?;
        resource::replace(file, "DATA", 0, &data).map_err(|e| e.to_string())?
    } else if n.changed > 0 {
        with_data(file, &mut kv)?
    } else {
        file.to_vec()
    };
    let white = if own { whiten(&out, n.changed > 0, target, o.from)? } else { None };
    Ok(match white {
        Some(white) => (white, Count { changed: n.changed + 1, ..n }),
        None => (out, n),
    })
}

/// One material with its reads of the gem's colour replaced by the chosen colour. With `bake`, an
/// expression that reads the gem becomes the chosen colour whole: with no gem, the other branch is
/// the one that shows.
pub fn recolor_material(file: &[u8], target: Rgb, bake: bool) -> Result<(Vec<u8>, usize), String> {
    let value = target.map(|n| n / 255.0);
    let gem = material::attribute_token("$GemColor");
    material::rewrite_expressions(file, |e| {
        let next = material::with_constant(&e.code, gem, &value)?;
        Ok(if next.is_some() && bake { Some(material::constant_expression(&value)) } else { next })
    })
}

/// A file of a set that failed to read: its path and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Failed {
    pub path: String,
    pub error: String,
}

/// A set's files in the chosen colour, read from the game's pak01.
#[derive(Debug, Clone, Default)]
pub struct Recolored {
    pub files: IndexMap<String, Vec<u8>>,
    pub changed: usize,
    pub skipped: usize,
    pub failed: Vec<Failed>,
}

/// The set of this name.
pub fn recolor_set(name: &str) -> Option<&'static RecolorSet> {
    crate::data::recolor_sets().iter().find(|(k, _)| k == name).map(|(_, s)| s)
}

/// Whether a set recolours the file at this path.
pub fn covers(set: &RecolorSet, p: &str) -> bool {
    let under = |prefixes: &[String]| prefixes.iter().any(|f| p.starts_with(f.as_str()));
    (p.ends_with(".vpcf_c") && (under(&set.own) || under(&set.shared)))
        || (p.ends_with(".vmat_c") && under(&set.materials))
}

/// One file of a set in the chosen colour (`bake`: as above), with how many colours changed; None
/// for a file the set does not cover.
pub fn recolor_one(
    set: &RecolorSet,
    p: &str,
    file: &[u8],
    target: Rgb,
    bake: bool,
) -> Option<Result<(Vec<u8>, Count), String>> {
    let under = |prefixes: &[String]| prefixes.iter().any(|f| p.starts_with(f.as_str()));
    if !covers(set, p) {
        return None;
    }
    if p.ends_with(".vmat_c") {
        return Some(recolor_material(file, target, bake).map(|(f, changed)| (f, Count { changed, skipped: 0 })));
    }
    // an ability's effect is baked: the game hands the gem to Sunder, not to Terror Wave
    // or Demon Zeal, whose tint then never ran and left Valve's blue
    let ability = under(&set.abilities);
    let o = Options {
        gem: !set.bake,
        own: Some(under(&set.own) || ability),
        bake: bake || ability,
        from: None,
    };
    Some(recolor_resource(file, target, &o))
}

/// The files of a set in the chosen colour, read from the game's pak01 (`bake`: as above). Files
/// that fail to read are reported and left out, so a mod carries Valve's own version of them.
pub fn recolor_files(index: &Index, set: &str, target: Rgb, bake: bool) -> Result<Recolored, String> {
    recolor_paths(index.paths(), &|p| index.read(p).ok().flatten(), set, target, bake)
}

/// recolor_files over any list of paths and a reader of them.
pub fn recolor_paths<'a>(
    paths: impl Iterator<Item = &'a str>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    set: &str,
    target: Rgb,
    bake: bool,
) -> Result<Recolored, String> {
    let def = recolor_set(set).ok_or_else(|| format!("recolor: no set {set}"))?;
    let mut out = Recolored::default();
    for p in paths.filter(|p| covers(def, p)) {
        let r = match read(p) {
            Some(file) => recolor_one(def, p, &file, target, bake).unwrap_or_else(|| Ok((file, Count::default()))),
            None => Err("recolor: a file the index names is not there".to_string()),
        };
        match r {
            Ok((file, n)) => {
                out.changed += n.changed;
                out.skipped += n.skipped;
                if n.changed > 0 {
                    out.files.insert(p.to_string(), file);
                }
            }
            Err(error) => out.failed.push(Failed { path: p.to_string(), error }),
        }
    }
    Ok(out)
}

/// A set recoloured into one VPK, from the game's pak01, for a hero whose item brings its gem, or
/// with `baked` for one whose item does not (but the paths `skip` names), with how many files went in.
pub fn build_recolor(
    index: &Index,
    set: &str,
    target: Rgb,
    baked: bool,
    skip: impl Fn(&str) -> bool,
) -> Result<(Vec<u8>, Recolored), String> {
    let mut r = recolor_files(index, set, target, baked || recolor_set(set).is_some_and(|s| s.bake))?;
    if r.files.is_empty() {
        return Err("recolor: nothing in the set took the colour".into());
    }
    r.files.retain(|p, _| !skip(&p.to_lowercase()));
    let entries: Vec<vpk::Entry> =
        r.files.iter().map(|(p, f)| vpk::entry_at(p, std::sync::Arc::from(f.clone()))).collect();
    Ok((vpk::build(&entries), r))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A compiled particle whose only colour is one written into it, with no gem tint: the shape of
    /// the cart's and the abilities' effects, which the game never hands the gem to.
    fn written_particle(rgb: [i32; 3]) -> Vec<u8> {
        let items = rgb
            .iter()
            .map(|v| {
                Node::new(Value::Number { ty: 11, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) })
            })
            .collect();
        let color = Node::new(Value::Array { items, element: Some(Element { ty: 11, flag: 0 }), ty: 10 });
        let mut root = IndexMap::new();
        root.insert("m_ConstantColor".to_string(), color);
        let data = kv3::write(&Block::made(Node::new(Value::Object(root.into())))).unwrap();
        resource::made(&[("DATA", data)])
    }

    #[test]
    fn embers_with_an_orange_picture_take_the_white_one_and_the_colour() {
        let sprite = Node { value: Value::Str("materials/particle/impact/fleks_ember.vtex".into()), flag: 1 };
        let root: IndexMap<String, Node> = [("m_hTexture".to_string(), sprite)].into_iter().collect();
        let data = kv3::write(&Block::made(Node::new(Value::Object(root.into())))).unwrap();
        let file = resource::made(&[("RERL", vec![0; 8]), ("DATA", data)]);
        let file = resource::with_references(&file, &["materials/particle/impact/fleks_ember.vtex"]).unwrap();
        let (out, n) = recolor_resource(&file, [64.0, 128.0, 255.0], &Options::default()).unwrap();
        assert_eq!(n.changed, 1);
        assert_eq!(resource::references(&out).unwrap(), ["materials/particle/impact/fleks.vtex"]);
        let kv = read_data(&out).unwrap();
        assert!(kv.strings.iter().any(|s| s == "materials/particle/impact/fleks.vtex"));
        let cells: Vec<Cell> = color_arrays(&kv, is_color_key)[0].1.iter().map(|c| c.unwrap()).collect();
        let [r, _, b] = [0, 1, 2].map(|c| kv.read_cell(cells[c]));
        assert!(b > r, "blue, not orange: {r} {b}");
        // somebody else's particle keeps its picture
        let o = Options { own: Some(false), ..Default::default() };
        assert_eq!(recolor_resource(&file, [64.0, 128.0, 255.0], &o).unwrap().0, file);
    }

    /// On the game's own files (MM_TEST_PAK01): nothing of the arcana's own is left drawing orange
    /// pictures. MM_TEST_OUT keeps the recoloured VPK to look at.
    #[test]
    #[ignore]
    fn the_games_techies_arcana_keeps_no_orange_picture() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let index = Index::open(std::path::Path::new(&pak)).unwrap();
        let (vpk, r) = build_recolor(&index, "techies-arcana", [64.0, 128.0, 255.0], false, |_| false).unwrap();
        let mut embers = 0;
        for (p, f) in r.files.iter().filter(|(p, _)| p.contains("/techies_arcana/")) {
            let names = resource::references(f).unwrap();
            assert!(!names.iter().any(|n| n.ends_with("fleks_ember.vtex")), "{p}");
            embers += usize::from(p.contains("pigsmoke_ash"));
        }
        assert_eq!(embers, 2, "the embers of both pipes are in the mod");
        if let Ok(out) = std::env::var("MM_TEST_OUT") {
            std::fs::write(out, vpk).unwrap();
        }
    }

    /// The gem's point is read by an operator Valve has written two ways: the newer one was not known
    /// here, so the blades of Rictus Ripper and the fire of Techies' cart kept their own colour.
    #[test]
    fn both_ways_of_reading_the_gem_are_tints() {
        let tints = |op: &str| {
            let text = format!("<!-- kv3 encoding:text:version{{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d}} format:generic:version{{7412167c-06e9-4698-aff2-e63eb59037e7}} -->\n{{ m_Initializers = [ {{ {op} m_nFieldOutput = 6 m_vOutputMax = [ 1.0, 1.0, 1.0 ] }} ] }}");
            gem_tints(&kv3::read(&crate::kv3_text::compile(&text).unwrap()).unwrap()).len()
        };
        assert_eq!(tints("_class = \"C_INIT_RemapCPtoVector\" m_nCPInput = 15"), 1);
        assert_eq!(tints("_class = \"C_INIT_RemapTransformToVector\" m_TransformInput = { m_nControlPoint = 15 }"), 1);
        assert_eq!(tints("_class = \"C_INIT_RemapTransformToVector\" m_TransformInput = { m_nControlPoint = 0 }"), 0);
    }

    /// Reported 2026-12-28 (#1163): Rubiline over the Techies arcana came out peach. Its gem has no
    /// blue, and the player's own gem was blended in. The tint makes the chosen colour from any gem.
    #[test]
    fn a_tint_makes_the_chosen_colour_from_any_gem() {
        let text = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{ m_Initializers = [ { _class = \"C_INIT_RemapCPtoVector\" m_nCPInput = 15 m_nFieldOutput = 6 m_vInputMax = [ 255.0, 255.0, 255.0 ] m_vOutputMax = [ 2.0, 2.0, 2.0 ] } ] }";
        let file = resource::made(&[("DATA", crate::kv3_text::compile(text).unwrap())]);
        let target = [209.0, 31.0, 161.0];
        let o = Options { gem: true, ..Default::default() };
        let (out, n) = recolor_resource(&file, target, &o).unwrap();
        assert_eq!((n.changed, n.skipped), (1, 0));
        let kv = read_data(&out).unwrap();
        let tint = gem_tints(&kv).remove(0);
        for end in [tint.lo.unwrap(), tint.hi.unwrap()] {
            let made = [0, 1, 2].map(|c| (num(&kv, &end[c]) * 255.0 / 2.0).round());
            assert_eq!(made, target);
        }
    }

    /// On the game's own files (MM_TEST_PAK01): every gem tint of every set makes the chosen colour,
    /// and a file written anew reads back with nothing else in it changed.
    #[test]
    fn every_gem_tint_of_the_game_takes_the_colour() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let index = Index::open(std::path::Path::new(&pak)).unwrap();
        let target = [209.0, 31.0, 161.0];
        let mut seen = 0;
        for (name, set) in crate::data::recolor_sets().iter().filter(|(_, s)| !s.bake) {
            for p in index.paths().filter(|p| covers(set, p) && p.ends_with(".vpcf_c")) {
                let file = index.read(p).unwrap().unwrap();
                let was = read_data(&file).unwrap();
                if gem_tints(&was).is_empty() {
                    continue;
                }
                let o = Options { gem: true, own: Some(false), ..Default::default() };
                let (out, _) = recolor_resource(&file, target, &o).unwrap();
                let now = read_data(&out).unwrap_or_else(|e| panic!("{name} {p}: {e}"));
                for t in gem_tints(&now) {
                    let (Some(lo), Some(hi)) = (&t.lo, &t.hi) else { continue };
                    assert!((0..3).all(|c| num(&now, &lo[c]) == num(&now, &hi[c])), "{name} {p}");
                    seen += 1;
                }
                fn bare(kv: &Block, n: &Node) -> String {
                    match &n.value {
                        Value::Object(m) => {
                            let tint = tint_of(kv, m).is_some();
                            let own = m.iter().filter(|(k, _)| !tint || !k.starts_with("m_vOutputM"));
                            own.map(|(k, x)| format!("{k}={};", bare(kv, x))).collect()
                        }
                        Value::Array { items, .. } => items.iter().map(|x| bare(kv, x) + ",").collect(),
                        Value::Number { .. } => num(kv, n).to_string(),
                        other => format!("{other:?}"),
                    }
                }
                assert_eq!(bare(&now, &now.root), bare(&was, &was.root), "{name} {p}");
            }
        }
        assert!(seen > 250, "{seen} tints");
    }

    /// Techies' arcana colours the cart and the abilities, not only the hero's ambient: their effects
    /// are the hero's own particles with colours written in and no gem tint, so the set must bake them
    /// (its `abilities`) rather than leave them as the shared files the gem never reaches.
    #[test]
    fn techies_arcana_bakes_the_cart_and_ability_particles() {
        let cart = "particles/units/heroes/hero_techies/techies_remote_cart_wheels.vpcf_c";
        let blast = "particles/units/heroes/hero_techies/techies_blast_off_fire.vpcf_c";
        let minefield = "particles/units/heroes/hero_techies/techies_minefield_pole_rope.vpcf_c";
        let paths = [cart, blast, minefield];
        let file = written_particle([255, 175, 0]);
        let read = |_: &str| Some(file.clone());
        let r = recolor_paths(paths.iter().copied(), &read, "techies-arcana", [64.0, 128.0, 255.0], true).unwrap();
        for p in paths {
            assert!(r.files.contains_key(p), "{p} took the chosen colour");
        }
        assert!(r.changed >= paths.len(), "every effect changed at least one colour");
    }
}
