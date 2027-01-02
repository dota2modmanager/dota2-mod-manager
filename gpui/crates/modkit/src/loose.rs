//! Cursors and fonts: the two kinds of mods that are not a VPK. Dota reads them as plain files out
//! of resource/cursor and panorama/fonts, so the mod is a zip the app lays over those folders,
//! keeping the game's own files to put back.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use mm_core::cursor_files::{ani_hotspot, parse_res, rgba_from_bmp, VSZ};
use mm_core::cursor_maker::{cursors_of, set_files, Drawn, GameCursor};
use mm_core::font_file::FontFile;
use mm_core::own_font::{covers, part_of, MAX_FONT};
use mm_core::safe_zip::{sha1_hex, write_zip};
use mm_core::{js, png_paint};
use serde_json::{json, Value};

use crate::game::{app_data, app_game_path, game_folder, read_file, resolve, write_file};
use crate::parts::Opts;
use crate::Out;

const SPOTS: &str = "hotspots.json";

/// The game's own files of one of these folders, under a cursor set or a font that is on now.
struct Stock {
    live: PathBuf,
    kept: Option<PathBuf>,
    /// What the app wrote there, by "<root>/<file>".
    written: Value,
    root: &'static str,
}

impl Stock {
    fn of(game: &str, root: &'static str, folder: &str) -> Stock {
        let backups = app_data().join("backups");
        // the app's copies are of the game in its settings, not of another one given by hand
        let same = app_game_path().is_some_and(|g| Path::new(&g) == Path::new(game));
        let written = std::fs::read(backups.join("written.json")).ok().filter(|_| same);
        Stock {
            live: Path::new(game).join("dota").join(folder),
            kept: same.then(|| backups.join(root)),
            written: written.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null),
            root,
        }
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        if let Some(b) = self.kept.as_ref().and_then(|k| std::fs::read(k.join(name)).ok()) {
            return Some(b);
        }
        let live = std::fs::read(self.live.join(name)).ok()?;
        let ours = self.written[format!("{}/{}", self.root, name.to_lowercase())].as_str();
        (ours != Some(sha1_hex(&live).as_str())).then_some(live)
    }

    fn names(&self) -> BTreeSet<String> {
        let mut all: BTreeSet<String> = js::dir_names(&self.live).into_iter().collect();
        all.extend(self.kept.iter().flat_map(|k| js::dir_names(k)));
        all.into_iter().filter(|n| self.read(n).is_some()).collect()
    }
}

/// Each cursor's point, by its name in cursor.res.
type Points = BTreeMap<String, (u32, u32)>;

fn game_cursors(stock: &Stock) -> Result<(Vec<GameCursor>, Points), String> {
    let list = cursors_of(&stock.names());
    if list.is_empty() {
        return Err("no cursors in the game's resource/cursor: check its files in Steam".into());
    }
    let res = stock.read("cursor.res").map(|b| parse_res(&String::from_utf8_lossy(&b))).unwrap_or_default();
    Ok((list, res))
}

/// Where a cursor of the game points, as shares of its picture. One without a file per size is asked
/// by its .ani: cursor.res gives two of those the point of another size.
fn points_at(stock: &Stock, res: &BTreeMap<String, (u32, u32)>, c: &GameCursor) -> (f64, f64) {
    let of = |(x, y): (u32, u32), size: f64| (f64::from(x) / size, f64::from(y) / size);
    let ani = || stock.read(&format!("{}.ani", c.name)).and_then(|b| ani_hotspot(&b));
    res.get(&format!("{}_vsz3", c.name))
        .map(|h| of(*h, 96.0))
        .or_else(|| ani().map(|h| of(h, 32.0)))
        .or_else(|| res.get(&c.name).map(|h| of(*h, 32.0)))
        .unwrap_or((0.0, 0.0))
}

/// The zip's own name, which the app shows, as the folder inside.
fn folder_name(out: &str) -> String {
    Path::new(out).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// modkit cursor --out work/cursors            the game's cursors as pictures
/// modkit cursor work/cursors --out my.zip     pictures as a cursor mod
pub fn cursor(opts: &Opts, out: Out) -> Result<u8, String> {
    let game = game_folder(opts.text("game"))?;
    let stock = Stock::of(&game, "cursor", "resource/cursor");
    let to = opts.text("out").ok_or("missing --out")?;
    let (list, res) = game_cursors(&stock)?;
    match opts.words.first() {
        None => open_cursors(&stock, &list, &res, to, out),
        Some(from) => make_cursors(&stock, &list, &res, from, to, &folder_name(to), out),
    }
}

fn open_cursors(
    stock: &Stock,
    list: &[GameCursor],
    res: &BTreeMap<String, (u32, u32)>,
    to: &str,
    out: Out,
) -> Result<u8, String> {
    let dir = PathBuf::from(resolve(to));
    let mut spots = serde_json::Map::new();
    for c in list {
        // some of Valve's largest files hold a picture of another size: the largest that is right
        let largest = c.files().into_iter().filter(|f| f.0.ends_with(".bmp")).filter_map(|(file, size)| {
            let (px, w, h) = rgba_from_bmp(&stock.read(&file)?).ok()?;
            ((w, h) == (size, size)).then_some((size, px))
        });
        let Some((size, px)) = largest.max_by_key(|l| l.0) else { continue };
        write_file(&dir.join(format!("{}.png", c.name)), &png_paint::encode_rgba(&px, size, size)?)?;
        let (x, y) = points_at(stock, res, c);
        let share = |v: f64| (v * 1000.0).round() / 1000.0;
        spots.insert(c.name.clone(), json!([share(x), share(y)]));
    }
    let n = spots.len();
    write_file(&dir.join(SPOTS), serde_json::to_string_pretty(&spots).map_err(|e| e.to_string())?.as_bytes())?;
    tell!(out, "{n} cursor(s) in {to}, and {SPOTS}: where each one points, as shares of the picture");
    Ok(0)
}

/// The picture a cursor is drawn from: its own, else the one for all of them.
fn picture_of(dir: &Path, name: &str) -> Option<PathBuf> {
    [name, "all"].iter().map(|n| dir.join(format!("{n}.png"))).find(|p| p.is_file())
}

fn make_cursors(
    stock: &Stock,
    list: &[GameCursor],
    res: &BTreeMap<String, (u32, u32)>,
    from: &str,
    to: &str,
    name: &str,
    out: Out,
) -> Result<u8, String> {
    let dir = PathBuf::from(resolve(from));
    let spots: Value = match std::fs::read(dir.join(SPOTS)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{SPOTS}: {e}"))?,
        Err(_) => Value::Null,
    };
    let (mut drawn, mut left) = (Vec::new(), Vec::new());
    for c in list {
        let Some(path) = picture_of(&dir, &c.name) else {
            left.push(c.name.as_str());
            continue;
        };
        let (px, w, h) = png_paint::decode_any(&read_file(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        if w != h {
            return Err(format!("{} is {w}x{h}: a cursor is a square", path.display()));
        }
        let mut pngs = BTreeMap::new();
        for size in VSZ {
            // a picture drawn for one size goes as it is: 32 pixels seldom survive shrinking
            let exact = path.with_extension(format!("{size}.png"));
            let png = match std::fs::read(&exact) {
                Ok(b) => b,
                Err(_) => png_paint::encode_rgba(&smaller(&px, w, size), size, size)?,
            };
            pngs.insert(size, png);
        }
        let own = [&c.name, "all"].iter().find_map(|n| {
            let at = spots[*n].as_array()?;
            Some((at.first()?.as_f64()?, at.get(1)?.as_f64()?))
        });
        drawn.push(Drawn { name: c.name.clone(), hot: own.unwrap_or_else(|| points_at(stock, res, c)), pngs });
    }
    let known = |n: &str| n == "all" || list.iter().any(|c| c.name == n);
    for file in js::dir_names(&dir).iter().filter_map(|n| n.strip_suffix(".png")) {
        let base = VSZ.iter().find_map(|s| file.strip_suffix(&format!(".{s}"))).unwrap_or(file);
        if !known(base) {
            tell!(out, "warning: the game has no cursor {base}");
        }
    }
    if drawn.is_empty() {
        return Err(format!("no pictures in {from}: cursor_default.png and so on, or all.png for every cursor"));
    }
    let files = set_files(list, res, &drawn)?;
    let entries: Vec<_> = files.into_iter().map(|(f, b)| (format!("{name}/cursor/{f}"), b)).collect();
    write_file(Path::new(&resolve(to)), &write_zip(&entries)?)?;
    tell!(out, "{to}: {} cursor(s), {} file(s)", drawn.len(), entries.len());
    if !left.is_empty() {
        tell!(out, "the game's own stay: {}", left.join(", "));
    }
    tell!(out, "a cursor mod is this zip, not a VPK: import it in the app");
    Ok(0)
}

/// A picture at a cursor's size. Colour counts by how solid it is, or the clear pixels around the
/// shape leave a dark rim; halving first keeps thin lines that one big step would skip.
fn smaller(px: &[u8], side: u32, to: u32) -> Vec<u8> {
    if side == to {
        return px.to_vec();
    }
    let n = (side as usize, to as usize);
    let mut out = Vec::with_capacity(n.1 * n.1 * 4);
    let span = side as f64 / f64::from(to);
    for y in 0..n.1 {
        for x in 0..n.1 {
            let (mut sum, mut solid, mut area) = ([0.0; 3], 0.0, 0.0);
            let range = |i: usize| (i as f64 * span, (i + 1) as f64 * span);
            let ((x0, x1), (y0, y1)) = (range(x), range(y));
            for sy in y0 as usize..(y1.ceil() as usize).min(n.0) {
                let high = (y1.min(sy as f64 + 1.0) - y0.max(sy as f64)).max(0.0);
                for sx in x0 as usize..(x1.ceil() as usize).min(n.0) {
                    let part = high * (x1.min(sx as f64 + 1.0) - x0.max(sx as f64)).max(0.0);
                    let p = &px[(sy * n.0 + sx) * 4..][..4];
                    let a = part * f64::from(p[3]);
                    for (s, c) in sum.iter_mut().zip(p) {
                        *s += a * f64::from(*c);
                    }
                    solid += a;
                    area += part;
                }
            }
            let colour = sum.map(|s| if solid > 0.0 { (s / solid).round() as u8 } else { 0 });
            out.extend(colour);
            out.push((solid / area.max(1e-9)).round() as u8);
        }
    }
    out
}

/// modkit font <font.ttf> [--title <font>] [--bold <font>] --out my.zip
pub fn font(opts: &Opts, out: Out) -> Result<u8, String> {
    let game = game_folder(opts.text("game"))?;
    let stock = Stock::of(&game, "fonts", "panorama/fonts");
    let to = opts.text("out").ok_or("missing --out")?;
    let mut fonts: Vec<(&str, FontFile)> = Vec::new();
    let given =
        [("text", opts.words.first().map(String::as_str)), ("bold", opts.text("bold")), ("title", opts.text("title"))];
    for (part, path) in given {
        let Some(path) = path else { continue };
        let bytes = read_file(Path::new(&resolve(path)))?;
        if bytes.len() > MAX_FONT {
            return Err(format!("{path} is over {} MB", MAX_FONT >> 20));
        }
        let font = FontFile::read(&bytes).map_err(|e| format!("{path}: {e}"))?;
        tell!(out, "{part}: {} ({path})", font.family().unwrap_or_else(|| "a font with no name".into()));
        for (what, letters) in
            [("digits", "0123456789"), ("Latin", "AZaz"), ("Cyrillic", "АЯаяёЁ"), ("signs", ".,:;!?+-%/()'\"")]
        {
            let none: String = letters.chars().filter(|c| !font.has(*c)).collect();
            if !none.is_empty() {
                tell!(out, "  warning: no {what} {none}: the game draws those in another font");
            }
        }
        fonts.push((part, font));
    }
    if fonts.is_empty() {
        return Err("missing a font: modkit font <text.ttf> [--bold <ttf>] [--title <ttf>] --out my.zip".into());
    }
    let bold = fonts.iter().any(|f| f.0 == "bold");
    let name = folder_name(to);
    let mut entries = Vec::new();
    for file in stock.names() {
        if part_of(&file, 0, false).is_none() {
            continue;
        }
        let Some(original) = stock.read(&file).and_then(|b| FontFile::read(&b).ok()) else { continue };
        let part = part_of(&file, original.weight(), bold);
        if let Some((_, f)) = fonts.iter().find(|(p, f)| Some(*p) == part && covers(f, &file)) {
            entries.push((format!("{name}/assets/custom/{file}"), f.dressed_as(&original)));
        }
    }
    if entries.is_empty() {
        return Err("none of the game's fonts is of these parts: check its files in Steam".into());
    }
    write_file(Path::new(&resolve(to)), &write_zip(&entries)?)?;
    tell!(out, "{to}: {} of the game's font files", entries.len());
    tell!(out, "a font mod is this zip, not a VPK: import it in the app");
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shrunk_cursor_keeps_its_colour_at_the_edge() {
        // red on the left half, clear black on the right, the border inside a pixel of the result
        let px: Vec<u8> = (0..96 * 96).flat_map(|i| if i % 96 < 49 { [200, 10, 10, 255] } else { [0; 4] }).collect();
        let small = smaller(&px, 96, 32);
        let edge = &small[16 * 4..][..4];
        assert_eq!(&edge[..3], [200, 10, 10]);
        assert_eq!(edge[3], 85);
        assert_eq!(small[20 * 4 + 3], 0);
    }

    #[test]
    fn a_set_of_pictures_becomes_the_games_files() {
        let dir = std::env::temp_dir().join(format!("modkit-cursor-{}", std::process::id()));
        let game = dir.join("game");
        let live = game.join("dota/resource/cursor");
        std::fs::create_dir_all(&live).unwrap();
        for (i, size) in VSZ.iter().enumerate() {
            let px = vec![9; (size * size * 4) as usize];
            let bmp = mm_core::cursor_files::bmp_from_rgba(&px, *size, *size);
            std::fs::write(live.join(format!("cursor_default_vsz{i}.bmp")), bmp).unwrap();
        }
        let stock = Stock { live, kept: None, written: Value::Null, root: "cursor" };
        let (list, res) = game_cursors(&stock).unwrap();
        let pics = dir.join("pics");
        let (pics, zip) = (pics.to_string_lossy().into_owned(), dir.join("my.zip").to_string_lossy().into_owned());
        let mut out = Vec::new();
        open_cursors(&stock, &list, &res, &pics, &mut out).unwrap();
        std::fs::write(Path::new(&pics).join(SPOTS), r#"{"cursor_default": [0.5, 0.25]}"#).unwrap();
        make_cursors(&stock, &list, &res, &pics, &zip, "My", &mut out).unwrap();
        let made = std::fs::read(&zip).unwrap();
        assert!(made.windows(30).any(|w| w == b"My/cursor/cursor_default_vsz3."));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
