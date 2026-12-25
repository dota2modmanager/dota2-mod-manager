use super::*;

#[test]
fn a_token_is_found_whatever_its_case() {
    let table = "\"lang\"\n{\n\t\"Tokens\"\n\t{\n\t\t\"DOTA_Trove_Title\"\t\t\"Trove of Terror\"\n\t}\n}\n";
    assert_eq!(localized(table, "#dota_trove_title").as_deref(), Some("Trove of Terror"));
    assert_eq!(localized(table, "#DOTA_Trove"), None);
}

/// On the game's own files: the column's tiles are listed with their words, the event has its two
/// switches, and the pak comes out with each of them off.
#[test]
fn the_games_menu_gives_its_tiles_and_takes_them_off() {
    let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
    let ix = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
    let read = |p: &str| ix.read(p).map_err(|e| e.to_string());
    let panels_of = MenuPanels { game: std::path::Path::new(""), lang: "russian" };
    let table = panels_of.table(&ix).unwrap();
    let list = items(&read, &table).unwrap();
    for i in &list {
        println!("{} | {} | {}", i.key, i.kind, i.title);
    }
    assert!(list.iter().any(|i| i.kind == "tile" && !i.title.is_empty()));
    let all: Vec<String> = list.iter().map(|i| i.key.clone()).collect();
    let find = |built: &Built, path: &str| built.entries.iter().find(|e| e.path() == path).map(|e| e.data.to_vec());
    // nothing hidden over the game's own files: nothing to change
    assert!(entries(&read, &read, &table, &[], None).unwrap().entries.is_empty());
    let built = entries(&read, &read, &table, &all, Some("d2mm/x.webm")).unwrap();
    assert!(built.skipped.is_empty(), "{:?}", built.skipped);
    let column = find(&built, CONTENTS).unwrap();
    let mut styled = Vec::new();
    let root = tree(&column).unwrap();
    attributes(&root, "style", &mut styled);
    assert_eq!(styled.len(), list.iter().filter(|i| i.kind == "tile").count());
    // both of the event's off with a movie behind the menu: the movie's background is forced
    for file in [DASHBOARD, MANAGER] {
        assert_eq!(forced(&find(&built, file).unwrap()).unwrap().as_deref(), Some(MOVIE_BACKGROUND));
    }
    // the art off and the block on: the event's background, with the movie in its layout
    let built = entries(&read, &read, &table, &[ART.to_string()], Some("d2mm/x.webm")).unwrap();
    assert!(built.skipped.is_empty(), "{:?}", built.skipped);
    assert!(find(&built, DASHBOARD).is_none(), "the game's already forces the event's");
    let event = built.entries.iter().find(|e| e.path().contains("/events/")).unwrap();
    let root = tree(&event.data).unwrap();
    let mut movies = Vec::new();
    attributes(&root, "src", &mut movies);
    assert!(movies.iter().any(|(_, src)| src == "s2r://d2mm/x.webm"));

    // a mod whose home page lost the column gets it back, the rest of its page kept
    let home = read(HOME).unwrap().unwrap();
    let bare = rewrite(&home, |root| {
        let page = panels(root, "DOTAHomePage").into_iter().next().unwrap();
        children(at_mut(root, &page)).retain(|c| attr(c, "id").as_deref() != Some("TodayPages"));
        Ok(())
    })
    .unwrap();
    assert!(panels(&tree(&bare).unwrap(), "DOTAFrontpageContents").is_empty());
    let back = with_column(&bare, &home).unwrap().unwrap();
    assert_eq!(panels(&tree(&back).unwrap(), "DOTAFrontpageContents").len(), 1);
}

/// The column's line numbers were left pointing into the game's file: a mod's shorter home page closed
/// the app at every start, and a longer one took numbers of its own for them.
#[test]
fn the_column_brings_its_numbers_with_it() {
    let layout = |inside: &str| {
        let text = format!(
            "{{ m_AST = {{ m_pRoot = {{ eType = \"ROOT\" vecChildren = [ {{ eType = \"PANEL\" name = \"DOTAHomePage\" \
             sourceLineColumn = [21, 22] vecChildren = [ {inside} ] }} ] }} }} }}"
        );
        let block = crate::kv3_text::compile(&text).unwrap();
        crate::resource::made(&[("LaCo", block)])
    };
    let line = |at: &str| format!("{{ eType = \"PANEL_ATTRIBUTE\" name = \"x\" value = \"y\" sourceLineColumn = {at} }},");
    let column = "{ eType = \"PANEL\" name = \"Panel\" sourceLineColumn = [812, 34] vecChildren = [ \
                  { eType = \"PANEL_ATTRIBUTE\" name = \"id\" child = { name = \"TodayPages\" } }, \
                  { eType = \"PANEL\" name = \"DOTAFrontpageContents\" } ] }";
    let game = layout(&format!("{}{column}", line("[300, 400]").repeat(50)));
    for lines in [0, 200] {
        let made = with_column(&layout(&line("[500, 600]").repeat(lines)), &game).unwrap().unwrap();
        let kv = block(&made).unwrap();
        let mut ids = Vec::new();
        attributes(&kv.root, "id", &mut ids);
        let at = ids[0].0.get("sourceLineColumn").unwrap().items();
        assert_eq!(at.iter().map(|n| kv.number_of(n).unwrap()).collect::<Vec<_>>(), [812.0, 34.0]);
    }
}
