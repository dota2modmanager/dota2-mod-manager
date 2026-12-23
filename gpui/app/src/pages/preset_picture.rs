//! A preset as a picture (issue #433): its mods' covers, its name, how many mods, and a QR code of
//! the site's link to it, which opens in the app or shows the mods to somebody who has not got it.
//! Easier to post in Discord or on a stream than a few hundred characters of link. It is an SVG
//! drawn with the library GPUI draws its own SVGs with; nothing leaves the machine until the
//! person pastes it.

use std::sync::{Arc, LazyLock};

use base64::Engine;
use gpui::{Image, Rgba};
use qrcodegen::{QrCode, QrCodeEcc};
use resvg::{tiny_skia, usvg};

const W: f32 = 1200.;
const H: f32 = 630.;
const PAD: f32 = 48.;
/// The white square of the code, unless a long link needs a larger one.
const QR_BOX: i32 = 300;
/// The white border a camera needs around the code.
const QUIET: i32 = 16;
/// How many covers the picture has room for.
pub const COVERS: usize = 8;
const COLS: usize = 4;

/// The picture's colours, out of the theme the window wears.
#[derive(Clone, Copy)]
pub struct Colours {
    pub back: Rgba,
    pub surface: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub primary: Rgba,
}

/// What the picture says.
pub struct PresetPicture {
    pub name: String,
    pub count: String,
    /// under the code: point a camera here
    pub hint: String,
    pub covers: Vec<Arc<Image>>,
    pub link: String,
    pub colours: Colours,
}

/// The fonts of the window, and the system's for the letters those have not got.
static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(include_bytes!("../../assets/fonts/Exo2-Bold.ttf").to_vec());
    db.load_font_data(include_bytes!("../../assets/fonts/Inter-Medium.ttf").to_vec());
    db.load_system_fonts();
    Arc::new(db)
});

fn tree(svg: &str) -> Option<usvg::Tree> {
    let opt = usvg::Options { fontdb: Arc::clone(&FONTS), ..Default::default() };
    usvg::Tree::from_str(svg, &opt).ok()
}

fn hex(c: Rgba) -> String {
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b))
}

/// `s` as text inside an SVG. Characters XML has no place for are dropped: a name comes from
/// whoever made the preset.
fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Font {
    family: &'static str,
    weight: u16,
    size: f32,
}

const TITLE: Font = Font { family: "'Exo 2'", weight: 700, size: 56. };
const COUNT: Font = Font { family: "Inter", weight: 500, size: 26. };
const SMALL: Font = Font { family: "Inter", weight: 500, size: 22. };

fn text_at(s: &str, f: Font, x: f32, y: f32, anchor: &str, fill: Rgba) -> String {
    format!(
        r#"<text x="{x}" y="{y}" text-anchor="{anchor}" font-family="{}" font-weight="{}" font-size="{}" fill="{}">{}</text>"#,
        f.family, f.weight, f.size, hex(fill), escape(s)
    )
}

fn width(s: &str, f: Font) -> f32 {
    let body = text_at(s, f, 0., 100., "start", gpui::rgb(0));
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"#);
    tree(&svg).map_or(0., |t| t.root().abs_bounding_box().width())
}

/// One line of `s` that fits `max` wide, cut with an ellipsis when it does not.
fn fit(s: &str, f: Font, max: f32) -> String {
    if width(s, f) <= max {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let cut = |n: usize| format!("{}…", chars[..n].iter().collect::<String>().trim_end());
    // the longest beginning that fits, by halving: each try lays the line out
    let (mut fits, mut over) = (1, chars.len());
    while over - fits > 1 {
        let mid = (fits + over) / 2;
        if width(&cut(mid), f) <= max { fits = mid } else { over = mid }
    }
    cut(fits)
}

/// Whether a code holds the link at all: a preset of hundreds of mods makes too long a one.
pub fn holds(link: &str) -> bool {
    code(link).is_some()
}

fn code(link: &str) -> Option<QrCode> {
    QrCode::encode_binary(link.as_bytes(), QrCodeEcc::Low).ok()
}

/// How large a square of the code is and the white box around it. A long link has many squares,
/// and one of a pixel or two is lost once Discord shrinks the picture: the box grows for it.
fn code_size(modules: i32) -> (i32, i32) {
    let cell = ((QR_BOX - QUIET * 2) / modules).max(3);
    (cell, (modules * cell + QUIET * 2).max(QR_BOX))
}

fn svg(p: &PresetPicture) -> Option<String> {
    let c = &p.colours;
    let qr = code(&p.link)?;
    let (cell, side) = code_size(qr.size());
    let side_f = side as f32;
    let left = W - PAD * 3. - side_f;
    let mut s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}">"#);
    s += &format!(r#"<rect width="{W}" height="{H}" fill="{}"/><rect width="{W}" height="6" fill="{}"/>"#, hex(c.back), hex(c.primary));

    let gap = 12.;
    let cw = (left - gap * (COLS as f32 - 1.)) / COLS as f32;
    let ch = (cw * 9. / 16.).round();
    for i in 0..COVERS {
        let x = PAD + (i % COLS) as f32 * (cw + gap);
        let y = 200. + (i / COLS) as f32 * (ch + gap);
        let place = format!(r#"x="{x}" y="{y}" width="{cw}" height="{ch}""#);
        s += &format!(r#"<rect {place} rx="14" fill="{}"/>"#, hex(c.surface));
        if let Some(img) = p.covers.get(i) {
            let data = base64::engine::general_purpose::STANDARD.encode(img.bytes());
            s += &format!(
                r#"<clipPath id="c{i}"><rect {place} rx="14"/></clipPath><image {place} clip-path="url(#c{i})" preserveAspectRatio="xMidYMid slice" href="data:{};base64,{data}"/>"#,
                img.format().mime_type()
            );
        }
    }

    s += &text_at(&fit(&p.name, TITLE, left), TITLE, PAD, 104., "start", c.text);
    s += &text_at(&fit(&p.count, COUNT, left), COUNT, PAD, 150., "start", c.muted);
    s += &text_at("Dota 2 Mod Manager · dota2modmanager.com", SMALL, PAD, H - PAD + 4., "start", c.muted);

    // the code on white, as every phone camera expects it
    let qx = W - PAD - side_f;
    let qy = ((H - side_f) / 2.).round() - 20.;
    s += &format!(r##"<rect x="{qx}" y="{qy}" width="{side}" height="{side}" rx="18" fill="#fff"/>"##);
    let off = (side - cell * qr.size()) / 2;
    let mut squares = String::new();
    for r in 0..qr.size() {
        for col in 0..qr.size() {
            if qr.get_module(col, r) {
                squares += &format!("M{} {}h{cell}v{cell}h-{cell}z", qx + (off + col * cell) as f32, qy + (off + r * cell) as f32);
            }
        }
    }
    s += &format!(r##"<path d="{squares}" fill="#000" shape-rendering="crispEdges"/>"##);
    s += &text_at(&fit(&p.hint, SMALL, side_f + PAD), SMALL, qx + side_f / 2., qy + side_f + 36., "middle", c.muted);
    s += "</svg>";
    Some(s)
}

/// The picture as a PNG. Lays text out and reads the system's fonts: not on the window's thread.
pub fn draw(p: &PresetPicture) -> Option<Vec<u8>> {
    let tree = tree(&svg(p)?)?;
    let mut map = tiny_skia::Pixmap::new(W as u32, H as u32)?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut map.as_mut());
    map.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(name: &str, link: &str) -> PresetPicture {
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(64, 36, image::Rgba([200, 40, 40, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let cover = Arc::new(Image::from_bytes(gpui::ImageFormat::Png, png.into_inner()));
        PresetPicture {
            name: name.into(),
            count: "14 модов".into(),
            hint: "Наведи камеру телефона".into(),
            covers: vec![cover; 3],
            link: link.into(),
            colours: Colours { back: gpui::rgb(0x14121a), surface: gpui::rgb(0x211f28), text: gpui::rgb(0xe8e0f0), muted: gpui::rgb(0xa09aac), primary: gpui::rgb(0xb8a0ff) },
        }
    }

    #[test]
    fn the_picture_shows_the_covers_and_the_code_of_the_link() {
        let link = "https://dota2modmanager.com/p/#AbCdEf0123456789";
        let p = picture("Ночной <лес> & \u{1}туман", link);
        let png = draw(&p).unwrap();
        if let Ok(to) = std::env::var("MM_TEST_PICTURE") {
            std::fs::write(to, &png).unwrap();
        }
        let map = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(map.dimensions(), (W as u32, H as u32));
        // the first cover's middle, and the empty place of the last one
        assert_eq!(map.get_pixel(PAD as u32 + 80, 240).0, [200, 40, 40, 255]);
        // every square of the code is where a camera looks for it
        let qr = code(link).unwrap();
        let (cell, side) = code_size(qr.size());
        let (x0, y0) = (W as i32 - PAD as i32 - side, (H as i32 - side) / 2 - 20);
        let off = (side - cell * qr.size()) / 2;
        for r in 0..qr.size() {
            for c in 0..qr.size() {
                let at = map.get_pixel((x0 + off + c * cell + cell / 2) as u32, (y0 + off + r * cell + cell / 2) as u32).0;
                assert_eq!(at[0] < 128, qr.get_module(c, r), "square {c},{r}");
            }
        }
    }

    #[test]
    fn a_long_name_is_cut_and_a_long_link_stays_readable() {
        let long = "Очень длинное имя пресета, которое никуда не влезет целиком";
        let cut = fit(long, TITLE, 700.);
        assert!(cut.ends_with('…') && width(&cut, TITLE) <= 700. && cut.chars().count() > 10, "{cut}");
        assert_eq!(fit("Лес", TITLE, 700.), "Лес");
        let link = "x".repeat(1800);
        assert!(draw(&picture("Лес", &link)).is_some());
        assert!(!holds(&"x".repeat(4000)));
        // the largest code there is still leaves room for the covers
        assert_eq!(code_size(177), (3, 563));
    }
}
