//! The Optimization window's levels of detail and its sliders, the sides of a tree or tower set,
//! and the map marks' line look: plain rules, as the web's catalog/decor/levels.ts, sides.ts and
//! line-style.ts. Each slider is a kind of thing with steps, each step taking out one more group
//! (mm-core looks/map_optimize.rs); a level of detail is a step for every slider, and moving a
//! slider by hand makes the level "custom".

use serde_json::{Map, Value, json};

pub const ALL_GROUPS: [&str; 16] = [
    "critters", "grass", "stains", "smallRocks", "rocks", "waterfalls", "river", "mapFx", "rays", "fires", "courierFx", "eventFx", "weather", "fowEdge", "dusk", "dark",
];

/// How the fog of war looks, not what it costs: a level of detail keeps it as it was.
const KEPT: [&str; 1] = ["fowEdge"];
/// The look of the map, not what it costs: a level of detail leaves it as it is.
pub const LOOK: [&str; 2] = ["dusk", "dark"];

/// Each slider's groups in the order its steps take them out.
pub const SLIDERS: [(&str, &[&str]); 10] = [
    ("plants", &["critters", "grass"]),
    ("debris", &["stains", "smallRocks", "rocks"]),
    ("water", &["waterfalls", "river"]),
    ("lights", &["rays", "fires"]),
    ("mapFx", &["mapFx"]),
    ("courierFx", &["courierFx"]),
    ("eventFx", &["eventFx"]),
    ("weather", &["weather"]),
    ("fowEdge", &["fowEdge"]),
    ("dark", &["dusk", "dark"]),
];

pub const LEVELS: [&str; 5] = ["original", "high", "medium", "low", "minimal"];

fn slider(id: &str) -> &'static [&'static str] {
    SLIDERS.iter().find(|(s, _)| *s == id).map_or(&[], |(_, g)| g)
}

/// Each level as a step per slider (a slider left out stays at 0).
fn level_steps(id: &str) -> &'static [(&'static str, usize)] {
    match id {
        "high" => &[("weather", 1), ("eventFx", 1)],
        "medium" => &[("weather", 1), ("eventFx", 1), ("courierFx", 1), ("plants", 1), ("debris", 1), ("lights", 1)],
        "low" => &[("weather", 1), ("eventFx", 1), ("courierFx", 1), ("plants", 1), ("debris", 2), ("lights", 2), ("mapFx", 1), ("water", 1)],
        "minimal" => &[("weather", 1), ("eventFx", 1), ("courierFx", 1), ("plants", 2), ("debris", 3), ("lights", 2), ("mapFx", 1), ("water", 2)],
        _ => &[],
    }
}

/// The groups the steps take out, in the window's order.
fn of_steps(steps: &[(&str, usize)]) -> Vec<String> {
    let want: Vec<&str> = steps.iter().flat_map(|(id, n)| slider(id).iter().take(*n).copied()).collect();
    ALL_GROUPS.iter().filter(|g| want.contains(g)).map(|g| g.to_string()).collect()
}

pub fn groups_of(level: &str) -> Vec<String> {
    of_steps(level_steps(level))
}

/// A level picked, the groups a level keeps (the fog's edge) as they were.
pub fn with_level(level: &str, groups: &[String]) -> Vec<String> {
    let picked = groups_of(level);
    ALL_GROUPS
        .iter()
        .filter(|g| picked.iter().any(|p| p == *g) || (KEPT.contains(g) && groups.iter().any(|x| x == *g)))
        .map(|g| g.to_string())
        .collect()
}

/// A slider's step: how many of its groups, from the first, are taken out.
pub fn step_of(id: &str, groups: &[String]) -> usize {
    slider(id).iter().take_while(|g| groups.iter().any(|x| x == *g)).count()
}

/// The groups with one slider moved to a step, the others as they were.
pub fn with_step(groups: &[String], id: &str, step: usize) -> Vec<String> {
    let steps: Vec<(&str, usize)> = SLIDERS.iter().map(|(s, _)| (*s, if *s == id { step } else { step_of(s, groups) })).collect();
    of_steps(&steps)
}

/// The level whose groups are exactly these (the look and the fog aside), or None for "custom".
pub fn level_of(groups: &[String]) -> Option<&'static str> {
    let mut set: Vec<&str> = groups.iter().map(String::as_str).filter(|g| !LOOK.contains(g) && !KEPT.contains(g)).collect();
    set.sort_unstable();
    set.dedup();
    LEVELS.iter().copied().find(|l| {
        let mut g: Vec<String> = groups_of(l);
        g.sort_unstable();
        g.len() == set.len() && g.iter().zip(&set).all(|(a, b)| a == b)
    })
}

/// The dark look's groups in a map's record: the build writes the darker step alone ("dark"), and
/// the slider counts its steps from the first group.
pub fn look_of_record(names: &[String]) -> Vec<String> {
    let last = LOOK.iter().enumerate().filter(|(_, g)| names.iter().any(|n| n == *g)).map(|(i, _)| i + 1).max().unwrap_or(0);
    LOOK[..last].iter().map(|g| g.to_string()).collect()
}

/// Groups of a record written before the steps named them (plants, debris, water, lights).
pub fn from_record(names: &[String]) -> Vec<String> {
    let old = |n: &str| -> Option<&'static [&'static str]> {
        Some(match n {
            "plants" => &["critters", "grass"],
            "debris" => &["stains", "smallRocks", "rocks"],
            "rocks" => &["smallRocks", "rocks"],
            "water" => &["waterfalls", "river"],
            "lights" => &["rays", "fires"],
            _ => return None,
        })
    };
    let want: Vec<&str> = names.iter().flat_map(|n| old(n).map_or_else(|| vec![n.as_str()], |g| g.to_vec())).collect();
    ALL_GROUPS.iter().filter(|g| want.contains(g)).map(|g| g.to_string()).collect()
}

pub fn same_set(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().all(|g| b.contains(g))
}

// --- sides (sides.ts) ---

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Which {
    #[default]
    Both,
    Radiant,
    Dire,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Sides {
    pub radiant: Option<String>,
    pub dire: Option<String>,
}

/// A set of the game's trees or towers, as map:state lists it.
#[derive(Clone, Debug)]
pub struct MapSet {
    pub id: String,
    pub name: String,
    pub radiant: bool,
    pub dire: bool,
}

impl MapSet {
    pub fn of(v: &Value) -> Option<Self> {
        let sides: Vec<&str> = v["sides"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let has = |s: &str| sides.contains(&s) && v["models"][s].as_str().is_some_and(|m| !m.is_empty());
        let set = MapSet { id: v["id"].as_str()?.to_string(), name: v["name"].as_str().unwrap_or("").to_string(), radiant: has("radiant"), dire: has("dire") };
        (set.radiant || set.dire).then_some(set)
    }
    pub fn on(&self, w: Which) -> bool {
        match w {
            Which::Both => true,
            Which::Radiant => self.radiant,
            Which::Dire => self.dire,
        }
    }
}

/// A tower set's name without its side ("Radiant Towers" off the end).
pub fn look_label(name: &str) -> String {
    let mut s = name.trim().to_string();
    for tail in [" Radiant Towers", " Dire Towers", " - Radiant Towers", " - Dire Towers", " Building Effects"] {
        if s.len() > tail.len() && s.to_lowercase().ends_with(&tail.to_lowercase()) {
            s.truncate(s.len() - tail.len());
            s = s.trim_end_matches([' ', '-']).to_string();
            break;
        }
    }
    if s.is_empty() { name.to_string() } else { s }
}

/// What a pick does to each side: a set goes on every side it has, of those being picked for.
pub fn sides_for(set: Option<&MapSet>, which: Which, was: &Sides) -> Sides {
    let want = |radiant: bool| set.filter(|s| if radiant { s.radiant } else { s.dire }).map(|s| s.id.clone());
    match which {
        Which::Both => Sides { radiant: want(true), dire: want(false) },
        Which::Radiant => Sides { radiant: want(true), dire: was.dire.clone() },
        Which::Dire => Sides { radiant: was.radiant.clone(), dire: want(false) },
    }
}

/// Which tile reads as picked on one side.
pub fn picked_of(chosen: &Sides, which: Which) -> Option<String> {
    match which {
        Which::Radiant => chosen.radiant.clone(),
        Which::Dire => chosen.dire.clone(),
        Which::Both => (chosen.radiant == chosen.dire).then(|| chosen.radiant.clone()).flatten(),
    }
}

/// For both sides, one tile per look: Valve's tower sets are an item per side under one name.
pub fn one_per_name(sets: &[MapSet]) -> Vec<MapSet> {
    let mut seen: Vec<String> = vec![];
    sets.iter()
        .filter(|o| {
            let n = look_label(&o.name);
            let fresh = !seen.contains(&n);
            seen.push(n);
            fresh
        })
        .cloned()
        .collect()
}

/// A look picked for both sides: each side takes the set of that name that has it.
pub fn both_sides(sets: &[MapSet], id: Option<&str>) -> Sides {
    let Some(look) = id.and_then(|id| sets.iter().find(|o| o.id == id)) else { return Sides::default() };
    let name = look_label(&look.name);
    let on = |radiant: bool| sets.iter().find(|o| look_label(&o.name) == name && if radiant { o.radiant } else { o.dire }).map(|o| o.id.clone());
    Sides { radiant: on(true), dire: on(false) }
}

/// Which tile reads as picked on both sides: the look both sides wear, by name.
pub fn picked_both(sets: &[MapSet], chosen: &Sides) -> Option<String> {
    let find = |id: &Option<String>| id.as_ref().and_then(|id| sets.iter().find(|o| &o.id == id));
    let (r, d) = (find(&chosen.radiant), find(&chosen.dire));
    let look = r.or(d)?;
    if let (Some(r), Some(d)) = (r, d)
        && look_label(&r.name) != look_label(&d.name)
    {
        return None;
    }
    if &both_sides(sets, Some(&look.id)) != chosen {
        return None;
    }
    let name = look_label(&look.name);
    one_per_name(sets).into_iter().find(|o| look_label(&o.name) == name).map(|o| o.id)
}

// --- the marks' line look (line-style.ts, mm-core looks/map_line_style.rs) ---

pub const OPACITY: (f32, f32, f32) = (0.3, 1.0, 0.7);
pub const WIDTH: (f32, f32, f32) = (0.5, 2.0, 1.0);

/// The marks on the ground, each with its record name and stock colour.
pub const MARKS: [(&str, u32); 8] = [
    ("terrain:highground-line", 0xf2291f),
    ("terrain:camp-borders", 0xfac747),
    ("terrain:ward-spots", 0x29f057),
    ("terrain:ward-vision", 0xdbe6ff),
    ("terrain:no-ward-zones", 0xeb2438),
    ("terrain:rune-spots", 0x1fe0f5),
    ("terrain:roshan-pit", 0xfa7a1f),
    ("terrain:tormentor-area", 0xf53dc7),
];

const PRESETS: [u32; 8] = [0xeb2438, 0xfac747, 0x29f057, 0x1fe0f5, 0x3b82f6, 0xf53dc7, 0xfa7a1f, 0xf0f4ff];

#[derive(Clone, Debug, PartialEq)]
pub struct LineStyle {
    pub opacity: f32,
    pub width: f32,
    /// a mark's own colour, by its record name; a mark left out wears its stock one
    pub colors: Vec<(String, u32)>,
}

impl Default for LineStyle {
    fn default() -> Self {
        LineStyle { opacity: OPACITY.2, width: WIDTH.2, colors: vec![] }
    }
}

fn round2(n: f32) -> f32 {
    (n * 100.).round() / 100.
}

pub fn stock_of(mark: &str) -> u32 {
    MARKS.iter().find(|(m, _)| *m == mark).map_or(0xffffff, |(_, c)| *c)
}

fn hex_of(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten()
}

impl LineStyle {
    /// A setting or a record's style, clamped and cleaned.
    pub fn of(v: &Value) -> Self {
        let num = |k: &str, (lo, hi, d): (f32, f32, f32)| v[k].as_f64().map_or(d, |n| round2((n as f32).clamp(lo, hi)));
        let colors = MARKS.iter().filter_map(|(m, _)| v["colors"][*m].as_str().and_then(hex_of).map(|c| (m.to_string(), c))).collect();
        LineStyle { opacity: num("opacity", OPACITY), width: num("width", WIDTH), colors }
    }

    pub fn to_json(&self) -> Value {
        let colors: Map<String, Value> = self.colors.iter().map(|(m, c)| (m.clone(), json!(format!("#{c:06x}")))).collect();
        // through f64 rounded: an f32's 0.7 is written 0.699999988
        let two = |n: f32| (f64::from(n) * 100.).round() / 100.;
        json!({ "opacity": two(self.opacity), "width": two(self.width), "colors": colors })
    }

    pub fn color(&self, mark: &str) -> u32 {
        self.colors.iter().find(|(m, _)| m == mark).map_or_else(|| stock_of(mark), |(_, c)| *c)
    }

    /// A mark's colour set, or cleared back to stock when it is the stock one.
    pub fn with_color(&self, mark: &str, c: u32) -> Self {
        let mut next = self.clone();
        next.colors.retain(|(m, _)| m != mark);
        if c != stock_of(mark) {
            next.colors.push((mark.to_string(), c));
        }
        next
    }

    pub fn same(&self, o: &Self) -> bool {
        let mut a = self.colors.clone();
        let mut b = o.colors.clone();
        a.sort();
        b.sort();
        (self.opacity - o.opacity).abs() < 1e-4 && (self.width - o.width).abs() < 1e-4 && a == b
    }

    pub fn is_default(&self) -> bool {
        self.same(&Self::default())
    }
}

/// Eight swatches for a mark: its stock colour first, then the shared pool.
pub fn presets_of(mark: &str) -> Vec<u32> {
    let mut out = vec![stock_of(mark)];
    for c in PRESETS {
        if out.len() >= 8 {
            break;
        }
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn levels_read_back_as_themselves() {
        for l in LEVELS {
            assert_eq!(level_of(&groups_of(l)), Some(l), "{l}");
        }
        assert_eq!(level_of(&s(&["weather"])), None);
        // the look and the fog's edge are not a level's business
        assert_eq!(level_of(&s(&["weather", "eventFx", "dark", "fowEdge"])), Some("high"));
    }

    #[test]
    fn a_level_keeps_the_fog_edge_as_it_was() {
        let g = with_level("minimal", &s(&["fowEdge"]));
        assert!(g.contains(&"fowEdge".to_string()));
        assert!(!with_level("minimal", &[]).contains(&"fowEdge".to_string()));
    }

    #[test]
    fn a_step_takes_its_groups_from_the_first() {
        let g = with_step(&[], "debris", 2);
        assert_eq!(g, s(&["stains", "smallRocks"]));
        assert_eq!(step_of("debris", &g), 2);
        // a slider moved leaves the others
        let g = with_step(&groups_of("medium"), "water", 2);
        assert_eq!(step_of("plants", &g), 1);
        assert_eq!(step_of("water", &g), 2);
        assert_eq!(with_step(&g, "water", 0).iter().filter(|x| *x == "river").count(), 0);
    }

    #[test]
    fn old_records_open_into_steps_and_dark_counts_from_the_first() {
        assert_eq!(from_record(&s(&["plants", "rocks"])), s(&["critters", "grass", "smallRocks", "rocks"]));
        assert_eq!(look_of_record(&s(&["base:x", "dark"])), s(&["dusk", "dark"]));
        assert_eq!(look_of_record(&s(&["dusk"])), s(&["dusk"]));
    }

    fn set(id: &str, name: &str, r: bool, d: bool) -> MapSet {
        MapSet { id: id.into(), name: name.into(), radiant: r, dire: d }
    }

    #[test]
    fn tower_looks_pair_up_by_name() {
        let sets = vec![set("1", "Winter Radiant Towers", true, false), set("2", "Winter Dire Towers", false, true), set("3", "Spring", true, true)];
        assert_eq!(one_per_name(&sets).len(), 2);
        let both = both_sides(&sets, Some("1"));
        assert_eq!(both, Sides { radiant: Some("1".into()), dire: Some("2".into()) });
        assert_eq!(picked_both(&sets, &both).as_deref(), Some("1"));
        assert_eq!(picked_both(&sets, &Sides { radiant: Some("1".into()), dire: None }), None);
        let one = sides_for(sets.get(2), Which::Dire, &both);
        assert_eq!(one, Sides { radiant: Some("1".into()), dire: Some("3".into()) });
        assert_eq!(picked_of(&one, Which::Both), None);
    }

    #[test]
    fn line_style_clamps_and_clears_stock_colours() {
        let l = LineStyle::of(&json!({ "opacity": 5, "width": 0.1, "colors": { "terrain:ward-spots": "#FF0000", "bogus": "#000000" } }));
        assert_eq!((l.opacity, l.width), (1.0, 0.5));
        assert_eq!(l.color("terrain:ward-spots"), 0xff0000);
        let back = l.with_color("terrain:ward-spots", stock_of("terrain:ward-spots"));
        assert!(back.colors.is_empty());
        assert!(LineStyle::of(&LineStyle::default().to_json()).is_default());
        assert_eq!(LineStyle::default().to_json()["opacity"], json!(0.7));
        assert_eq!(presets_of("terrain:no-ward-zones")[0], 0xeb2438);
        assert_eq!(presets_of("terrain:no-ward-zones").len(), 8);
    }
}
