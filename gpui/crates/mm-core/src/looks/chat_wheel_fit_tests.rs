use super::*;

const GAME: &str = r#""chat_wheel"
{
	"messages"
	{
		"1" { "axe_laugh" { "message_id" "1001" "sound" "axe" } "axe_deny" { "message_id" "1002" } }
		"150" { "bex_laugh" { "message_id" "150001" "label" "{ odd }" } "bex_deny" { "message_id" "150002" } }
	}
}"#;

const MOD: &str = "\u{feff}\"chat_wheel\"
{
	\"messages\"
	{
		\"1\" { \"axe_laugh\" { \"message_id\" \"1001\" \"always_unlocked\" \"1\" } }
	}
}";

const LIST: &str = "scripts/chat_wheel_heroes.txt";

fn phrases(text: &[u8]) -> Vec<String> {
    let mut have = HashSet::new();
    names(text, root(text).unwrap(), &mut have).unwrap();
    let mut out: Vec<String> = have.into_iter().map(|n| String::from_utf8(n).unwrap()).collect();
    out.sort();
    out
}

#[test]
fn a_mods_list_gets_the_phrases_only_the_game_has() {
    let made = filled(MOD.as_bytes(), GAME.as_bytes()).unwrap().expect("it lacks some");
    assert_eq!(phrases(&made), ["axe_deny", "axe_laugh", "bex_deny", "bex_laugh"]);
    let text = String::from_utf8(made.clone()).unwrap();
    // the mod's own word on a phrase it has stays, and a group it has is not made twice
    assert!(text.contains("always_unlocked") && !text.contains("\"sound\""));
    assert_eq!((text.matches("\"1\" {").count(), text.matches("\"150\"").count()), (1, 1));
    assert_eq!(filled(&made, GAME.as_bytes()).unwrap(), None);
    assert!(filled(b"\"chat_wheel\" {", GAME.as_bytes()).is_err());
}

#[test]
fn the_app_s_pak_lies_over_the_mod_and_goes_with_it() {
    let dir = std::env::temp_dir().join(format!("mm-wheel-{}", uuid::Uuid::new_v4().simple()));
    let game = dir.join("game");
    std::fs::create_dir_all(game.join("dota_russian")).unwrap();
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let pak = |text: &str| crate::vpk::build(&[crate::vpk::entry_at(LIST, text.as_bytes().to_vec().into())]);
    std::fs::write(game.join("dota/pak01_dir.vpk"), pak(GAME)).unwrap();
    let inst = Installer::new(Some(game.clone()), "russian");
    let mut lib = Library::new(&dir);
    let files = write_pak(&inst, &pak(MOD)).unwrap();
    let theirs = lib.add(&json!({ "name": "Phrases", "categoryId": "other", "files": files_json(&files) }), None).unwrap();
    let go = |lib: &mut Library| sync(&inst, lib, &game, &mut |_| {}).unwrap();
    assert!(go(&mut lib));
    let fit = lib.list().iter().find(|r| is_fit(r)).cloned().expect("the pak");
    let now = lib.find(&theirs["id"]).cloned().unwrap();
    assert!(inst.slot_number(&fit) < inst.slot_number(&now), "over the mod");
    let on_disk = game.join("dota_russian").join(fit["files"][0]["relPath"].as_str().unwrap());
    let read = crate::vpk::Index::open(&on_disk).unwrap().read(LIST).unwrap().unwrap();
    assert_eq!(phrases(&read).len(), 4);
    // nothing changed: nothing written
    assert!(!go(&mut lib));
    // the mod switched off: its lists are not in the game, and neither is this
    inst.set_enabled(&files_of(&now["files"]), false, None).unwrap();
    lib.set_enabled(&now["id"], false, None).unwrap();
    assert!(go(&mut lib));
    assert!(!lib.list().iter().any(is_fit) && !on_disk.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
