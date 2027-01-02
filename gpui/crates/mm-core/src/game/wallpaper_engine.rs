//! A wallpaper of Wallpaper Engine as a picture or a movie for Dota's menu, asked for in Discord on
//! 2026-12-28. Steam gives a wallpaper only to those who own the program and are subscribed to it,
//! so the app downloads nothing: it takes what Steam has already put on the disk, in
//! steamapps/workshop/content/431960/<id>, with a project.json that says what it is.
//!
//! A "video" is a movie file. A "scene" or a "web" page is drawn by Wallpaper Engine itself, and
//! from those only the preview picture can be had.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

/// Wallpaper Engine in Steam.
const APP: &str = "431960";

#[derive(Debug, PartialEq)]
pub struct Wallpaper {
    pub title: String,
    pub file: PathBuf,
    /// only the preview of a wallpaper that is no movie
    pub preview: bool,
}

#[derive(Debug, PartialEq)]
pub enum Missing {
    /// not a link to a wallpaper, nor its number
    Link,
    /// Steam has not got it on this computer
    NotHere,
    /// it is here, and has neither a movie nor a picture
    Nothing,
}

/// The wallpaper's number out of its page's link, or the number itself.
pub fn id_of(link: &str) -> Option<&str> {
    let link = link.trim();
    let at = link.split(['?', '&', '#']).find_map(|p| p.strip_prefix("id=")).unwrap_or(link);
    ((6..=20).contains(&at.len()) && at.bytes().all(|b| b.is_ascii_digit())).then_some(at)
}

/// A file the project names, inside its folder only: the text is a stranger's.
fn inside(folder: &Path, name: &Value) -> Option<PathBuf> {
    let name = Path::new(name.as_str().filter(|n| !n.is_empty())?);
    let plain = name.components().all(|c| matches!(c, Component::Normal(_)));
    Some(folder.join(name)).filter(|p| plain && p.is_file())
}

fn read(folder: &Path) -> Result<Wallpaper, Missing> {
    let text = std::fs::read(folder.join("project.json")).map_err(|_| Missing::NotHere)?;
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
    let p: Value = serde_json::from_slice(text).map_err(|_| Missing::Nothing)?;
    let title = p["title"].as_str().unwrap_or("").trim().to_string();
    let movie = p["type"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("video"));
    if let Some(file) = movie.then(|| inside(folder, &p["file"])).flatten() {
        return Ok(Wallpaper { title, file, preview: false });
    }
    let file = inside(folder, &p["preview"]).ok_or(Missing::Nothing)?;
    Ok(Wallpaper { title, file, preview: true })
}

/// The wallpaper a link leads to, in the first of the steamapps folders that has it.
pub fn find_in(steamapps: &[PathBuf], link: &str) -> Result<Wallpaper, Missing> {
    let id = id_of(link).ok_or(Missing::Link)?;
    steamapps
        .iter()
        .map(|l| l.join("workshop/content").join(APP).join(id))
        .find(|f| f.join("project.json").is_file())
        .map_or(Err(Missing::NotHere), |f| read(&f))
}

pub fn find(link: &str) -> Result<Wallpaper, Missing> {
    find_in(&crate::steam::steamapps(), link)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_gives_its_number() {
        for (link, id) in [
            ("https://steamcommunity.com/sharedfiles/filedetails/?id=3012345678", Some("3012345678")),
            ("https://steamcommunity.com/sharedfiles/filedetails/?id=3012345678&searchtext=rain", Some("3012345678")),
            (" steam://url/CommunityFilePage/?l=russian&id=3012345678 ", Some("3012345678")),
            ("3012345678", Some("3012345678")),
            ("https://steamcommunity.com/id/someone", None),
            ("?id=../../570", None),
            ("", None),
        ] {
            assert_eq!(id_of(link), id, "{link}");
        }
    }

    #[test]
    fn a_video_gives_its_movie_and_a_scene_its_preview() {
        let root = std::env::temp_dir().join(format!("mm-wallpaper-{}", uuid::Uuid::new_v4().simple()));
        let put = |id: &str, project: &str, files: &[&str]| {
            let d = root.join("workshop/content/431960").join(id);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("project.json"), project).unwrap();
            for f in files {
                std::fs::write(d.join(f), b"x").unwrap();
            }
        };
        put("100000", r#"{"type":"Video","title":" Rain ","file":"rain.mp4","preview":"preview.gif"}"#, &["rain.mp4", "preview.gif"]);
        put("100001", r#"{"type":"scene","title":"City","file":"scene.json","preview":"preview.jpg"}"#, &["preview.jpg"]);
        put("100002", r#"{"type":"video","file":"../100000/rain.mp4"}"#, &[]);
        let folders = [root.join("none"), root.clone()];
        let got = |id: &str| {
            find_in(&folders, id).map(|w| (w.title, w.file.file_name().unwrap().to_string_lossy().into_owned(), w.preview))
        };
        assert_eq!(got("100000"), Ok(("Rain".into(), "rain.mp4".into(), false)));
        assert_eq!(got("100001"), Ok(("City".into(), "preview.jpg".into(), true)));
        assert_eq!(got("100002"), Err(Missing::Nothing), "a path out of its folder is not followed");
        assert_eq!(got("100003"), Err(Missing::NotHere));
        assert_eq!(got("rain"), Err(Missing::Link));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
