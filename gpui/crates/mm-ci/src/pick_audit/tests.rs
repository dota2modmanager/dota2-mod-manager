//! The audit's reading of a model, its judgments, the picks it builds and the ranking, on facts made
//! here; the run on the game's files is `mm-ci pick-audit`.

use mm_core::arcana_notes::ArcanaBase;
use mm_core::item_builder_slots::{ItemSlot, PersonaOf, SlotOption};
use mm_core::vpk::entry_at;

use super::checks::*;
use super::facts::*;
use super::picks::*;
use super::report::*;
use super::*;

const ARMS: &str = "materials/arms.vmat";
const STOCK: &str = "models/heroes/es/bracers.vmdl";

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}
fn named(name: &str, refs: &[&str]) -> ModelFacts {
    let materials = refs.iter().filter(|r| r.ends_with(".vmat")).map(|r| r.to_string()).collect();
    ModelFacts { name: name.into(), refs: s(refs), materials, ..Default::default() }
}
fn grouped(choices: &[(&str, i64, &str)], shown: &[usize]) -> ModelFacts {
    let choices: Vec<Choice> =
        choices.iter().map(|(g, c, p)| Choice { group: g.to_string(), choice: *c, part: p.to_string() }).collect();
    ModelFacts { shown: shown.iter().map(|i| choices[*i].clone()).collect(), choices, ..Default::default() }
}
fn stock() -> ModelFacts {
    ModelFacts { parts: s(&["es_right", "es_left"]), ..named(STOCK, &["materials/bracers.vmat"]) }
}
fn kind_at(v: Verdict) -> &'static str {
    match v {
        Ok(k) | Err((k, _)) => k,
    }
}

#[test]
fn who_sits_at_a_picks_stock_path() {
    let (want, stock) = (named("models/items/arms.vmdl", &[ARMS]), stock());
    let none = |_: &ModelFacts| vec![];
    let at = |x: Option<&ModelFacts>, base: Option<&ModelFacts>, body: Option<&ModelFacts>| {
        kind_at(judge_own_path(&OwnPath { x, want: vec![&want], stock: Some(&stock), base, body, textures: &none }))
    };
    assert_eq!(at(Some(&named("models/items/arms.vmdl", &[ARMS, "particles/added.vpcf"])), None, None), "own");
    assert_eq!(at(None, None, None), "missing");
    assert_eq!(at(Some(&stock), None, None), "stock");
    assert_eq!(at(Some(&named("models/other.vmdl", &[])), None, None), "other");
    // Planetfall's base at its Bracers' path was the stock bracers compiled again (2026-12-14)
    let again = ModelFacts { parts: s(&["es_right"]), ..named(STOCK, &["materials/bracers.vmat"]) };
    assert_eq!(at(Some(&again), Some(&again), None), "base-stock");
    let rebuilt = named(STOCK, &[ARMS]);
    assert_eq!(at(Some(&rebuilt), Some(&rebuilt), None), "base-part");
    let own = named(STOCK, &["materials/base/arms.vmat"]);
    assert_eq!(at(Some(&own), Some(&own), None), "base-unsure");
    let empty = named(STOCK, &[]);
    assert_eq!(at(Some(&empty), Some(&empty), None), "base-empty");
    assert_eq!(at(Some(&empty), Some(&empty), Some(&named("body", &[ARMS]))), "base-body");
}

#[test]
fn a_texture_both_name_says_nothing_and_the_parts_own_does() {
    let (want, stock) = (named("models/items/arms.vmdl", &[ARMS]), stock());
    let textures = |f: &ModelFacts| match f.materials[0].as_str() {
        "materials/bracers.vmat" => s(&["stock.vtex", "mask.vtex"]),
        _ => s(&["arms.vtex", "mask.vtex"]),
    };
    let judge = |x: &ModelFacts| {
        kind_at(judge_base(x, &OwnPath { x: None, want: vec![&want], stock: Some(&stock), base: None, body: None, textures: &textures }))
    };
    assert_eq!(judge(&named(STOCK, &["materials/bracers.vmat"])), "base-stock");
    assert_eq!(judge(&named(STOCK, &["materials/base/arms.vmat"])), "base-part");
}

#[test]
fn a_missing_file_fails_by_its_kind_and_valves_own_gaps_do_not() {
    let own = "materials/own.vmat_c";
    let has = |p: &str| [own, "materials/game.vmat_c"].contains(&p);
    let f = named("models/x.vmdl", &["materials/game.vmat", "materials/own.vmat", "models/gone.vmesh", "materials/gone.vmat", "models/valve.vmesh"]);
    let original = named("models/x.vmdl", &["models/valve.vmesh"]);
    let refs = |_: &str| s(&["textures/gone.vtex"]);
    assert_eq!(
        unresolved(&f, &has, &|p| p == own, &refs, Some(&original)),
        [
            ("unresolved-texture", "textures/gone.vtex (in materials/own.vmat)".to_string()),
            ("unresolved-mesh", "models/gone.vmesh".to_string()),
            ("unresolved-material", "materials/gone.vmat".to_string()),
        ]
    );
}

#[test]
fn a_styles_material_set_has_to_be_set_0_and_drawn() {
    let (plain, gold) = (s(&["plain", "eyes"]), s(&["gold", "eyes"]));
    let made = |groups: &[&Vec<String>], drawn: &[&str]| ModelFacts {
        groups: groups.iter().map(|g| g.to_vec()).collect(),
        drawn: s(drawn),
        ..Default::default()
    };
    let want = made(&[&plain, &gold], &["plain", "eyes"]);
    assert!(judge_skin(&made(&[&gold, &gold], &["gold", "eyes"]), &want, 1).is_ok());
    assert_eq!(kind_at(judge_skin(&want, &want, 1)), "style-skin");
    assert_eq!(kind_at(judge_skin(&made(&[&gold, &gold], &["plain"]), &want, 1)), "style-skin");
    assert!(judge_skin(&want, &want, 0).is_ok());
    let merged = s(&["gold", "eyes", "plain", "gold"]);
    assert!(judge_skin(&made(&[&merged, &gold], &["gold", "eyes"]), &want, 1).is_ok(), "a second model's after the set's own");
}

#[test]
fn an_arcana_group_shows_the_level_or_its_last_choice() {
    let refit = |shown| grouped(&[("arcana", 0, "_dummy"), ("arcana", 1, "arms"), ("arcana", 2, "arms_1")], &[shown]);
    assert_eq!(kind_at(judge_arcana_group(&refit(0), 1)), "arcana-group");
    assert!(judge_arcana_group(&refit(1), 1).is_ok());
    assert!(judge_arcana_group(&grouped(&[("arcana", 0, "blade")], &[0]), 2).is_ok(), "past the last choice is the last");
    assert!(judge_arcana_group(&stock(), 1).is_ok(), "no such group");
}

#[test]
fn a_model_plays_the_stock_activity_under_each_number() {
    let plays = |all: &[(&str, &str)]| ModelFacts {
        plays: all.iter().map(|(act, shows)| (act.to_string(), shows.to_string())).collect(),
        ..Default::default()
    };
    let (idle, run) = (("act_dota_idle", "stand"), ("act_dota_run", "walk"));
    let plain = plays(&[("", "bind"), idle, run]);
    assert!(judge_animations(&plays(&[("act_other", "x"), idle, run, ("act_more", "y")]), &plain).is_ok());
    assert_eq!(kind_at(judge_animations(&plays(&[idle, run]), &plain)), "animation");
    assert_eq!(kind_at(judge_animations(&plays(&[]), &plain)), "animation", "no sequences of its own");
    // the item's run took the activity, and the plain one shows it under its number
    let own = ("act_dota_run", "glide");
    assert!(judge_animations(&plays(&[("", "bind"), idle, ("", "glide"), own]), &plain).is_ok());
    assert_eq!(kind_at(judge_animations(&plays(&[("", "bind"), idle, ("", "walk"), own]), &plain)), "animation");
    assert!(judge_animations(&plays(&[]), &plays(&[idle])).is_ok(), "a wearable");
}

#[test]
fn the_arcana_level_is_the_worn_styles() {
    let visuals = b"\"visuals\"\n{\n\"asset_modifier0\"\n{\n\"type\" \"arcana_level\"\n\"level\" \"1\"\n\"style\" \"0\"\n}\n\"asset_modifier1\"\n{\n\"type\" \"arcana_level\"\n\"level\" \"2\"\n\"style\" \"1\"\n}\n}";
    assert_eq!((arcana_level(visuals, 0).unwrap(), arcana_level(visuals, 1).unwrap()), (1, 2));
}

fn slot(name: &str, target: &str, hero: &str, options: &[(&str, usize)], persona: Option<bool>) -> ItemSlot {
    let options = options
        .iter()
        .map(|(id, n)| SlotOption { id: id.to_string(), name: id.to_string(), styles: (*n > 1).then(|| vec!["a".into(); *n]), ..Default::default() })
        .collect();
    let persona = persona.map(|part| PersonaOf { hero: hero.into(), part });
    ItemSlot { slot: name.into(), target_id: target.into(), hero_ids: s(&[hero]), options, persona, ..Default::default() }
}

#[test]
fn every_item_in_each_style_a_personas_with_it_and_an_arcana_over_its_base() {
    let slots = [
        slot("head", "1", "es", &[("12692", 2)], None),
        slot("arms", "2", "es", &[("34379", 1), ("500", 2)], None),
        slot("belt", "3", "es", &[("600", 1)], None),
        slot("selector", "5", "pudge", &[("13786", 1)], Some(false)),
        slot("weapon_p", "6", "pudge", &[("800", 1)], Some(true)),
    ];
    let base = |id: &str, hero: &str, item: &str, styles: Option<Vec<u64>>, persona: Option<bool>| ArcanaBase {
        id: id.into(),
        hero: hero.into(),
        item: item.into(),
        styles,
        parts: s(&[item]),
        persona,
        ..Default::default()
    };
    let bases = [
        base("pf", "es", "12692", Some(vec![0]), None),
        base("pf2", "es", "12692", Some(vec![1]), None),
        base("toy", "pudge", "13786", None, Some(true)),
    ];
    let made = |item: &dyn Fn(&str) -> bool| {
        audit_picks(&Offer {
            slots: &slots,
            bases: &bases,
            base_paths: &|_| Some(HashSet::from(["m2".to_string()])),
            stock_path: &|id| Some(format!("m{id}")),
            hero: &|_| true,
            item,
            combos: true,
        })
    };
    let picks = made(&|_| true);
    assert!(picks.iter().any(|p| p.key == "head:12692:1" && p.focus() == &Pick::new("head", "12692", 1)));
    assert_eq!(Pick::new("head", "12692", 1).record()["effectId"], "style-1");
    let cleaver = picks.iter().find(|p| p.focus().item == "800").unwrap();
    assert_eq!(cleaver.picks[0].item, "13786", "with the persona picked");
    // the arms' path is the base's; the belt's is not, so the belt does not meet it
    let combos: Vec<&str> = picks.iter().filter(|p| p.combo).map(|p| p.key.as_str()).collect();
    assert_eq!(combos, ["pf:0:arms:34379:0", "pf:0:arms:500:0", "pf2:1:arms:34379:0", "pf2:1:arms:500:0", "pf2:1:arms:500:1"]);
    assert_eq!(made(&|id| id == "34379").len(), 3);
}

#[test]
fn a_set_is_worn_whole_alone_and_with_its_heros_arcana() {
    use mm_core::item_builder_sets::{ItemSet, SetPiece};
    let slots = [slot("head", "1", "es", &[("12692", 2), ("40", 1)], None), slot("arms", "2", "es", &[("41", 2)], None)];
    let base = ArcanaBase { id: "pf".into(), hero: "es".into(), item: "12692".into(), ..Default::default() };
    let piece = |slot: &str, id: &str, styles: Option<usize>| SetPiece::Fits {
        name: id.into(),
        item_id: id.into(),
        fits: true,
        slot: slot.into(),
        slot_label: String::new(),
        styles,
        rarity: None,
    };
    let set = |id: &str, pieces: Vec<SetPiece>, styles: usize| ItemSet {
        id: id.into(),
        name: id.into(),
        hero_ids: s(&["es"]),
        fit: pieces.len(),
        hero_label: String::new(),
        pieces,
        rarity: String::new(),
        date: String::new(),
        event: String::new(),
        name_token: String::new(),
        desc_token: String::new(),
        styles,
    };
    let sets = [set("7", vec![piece("head", "40", None), piece("arms", "41", Some(2))], 2), set("8", vec![piece("head", "40", None)], 1)];
    let bases = [base];
    let made = |combos: bool| {
        let offer = Offer {
            slots: &slots,
            bases: &bases,
            base_paths: &|_| None,
            stock_path: &|_| None,
            hero: &|_| true,
            item: &|_| true,
            combos,
        };
        audit_sets(&offer, &sets)
    };
    // the arcana takes the head's slot: the set of a head alone has nothing left to wear with it
    let all = made(true);
    let keys: Vec<&str> = all.iter().map(|p| p.key.as_str()).collect();
    let first = ["set:7:0", "set:7:0+12692:0", "set:7:0+12692:1", "set:7:1", "set:7:1+12692:0", "set:7:1+12692:1", "set:8:0"];
    assert_eq!(keys, first);
    assert_eq!((all[3].from, &all[3].picks), (0, &vec![Pick::new("head", "40", 0), Pick::new("arms", "41", 1)]));
    assert_eq!((all[2].from, &all[2].picks), (1, &vec![Pick::new("head", "12692", 1), Pick::new("arms", "41", 0)]));
    assert_eq!(all[2].line(), "es: 12692@1, 41@0  # 7");
    assert_eq!(made(false).len(), 3);
}

#[test]
fn the_ranking_and_a_cell_kept_as_written() {
    let pick = |key: &str| AuditPick {
        key: key.into(),
        hero: "x".into(),
        picks: vec![Pick::new("item:x", key, 0)],
        from: 0,
        context: Some("a\\|b".into()),
        combo: false,
        name: String::new(),
    };
    let picks = [pick("a"), pick("b"), pick("c")];
    let fail = |i: usize, kind: &'static str, path: &str, detail: &str| Failed {
        pick: &picks[i],
        mode: "files",
        findings: vec![Finding { kind, path: path.into(), detail: detail.into() }],
    };
    let results =
        [fail(0, "unresolved-other", "p", "x.vanim"), fail(1, "unresolved-other", "p", "x.vanim"), fail(2, "base-stock", "p\\q", "r|s\nt")];
    let ranked = rank_kinds(&results);
    assert_eq!(ranked.iter().map(|k| (k.kind, k.score(), k.causes.len())).collect::<Vec<_>>(), [("base-stock", 3, 1), ("unresolved-other", 2, 1)]);
    let text = markdown(&ranked, &[]);
    let row = text.lines().find(|l| l.starts_with("| x |")).unwrap();
    assert!(row.contains("a\\\\\\|b") && row.contains("p\\\\q") && row.contains("r\\|s t"), "{row}");
}

#[test]
fn the_tables_pak_keeps_the_first_file_of_a_path() {
    let e = |p: &str, d: &str| entry_at(p, d.as_bytes().to_vec().into());
    let (one, two, base) = ([e("a.txt", "pick")], [e("a.txt", "second")], [e("a.txt", "base"), e("b.txt", "base b")]);
    let out = table_entries([&one[..], &two[..]], &base);
    assert_eq!(out.iter().map(|e| e.data.to_vec()).collect::<Vec<_>>(), [b"pick".to_vec(), b"base b".to_vec()]);
}
