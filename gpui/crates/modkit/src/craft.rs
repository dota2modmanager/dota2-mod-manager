//! Building a mod with nothing but the game installed: its files opened as sources a person can
//! edit (`open`), edited sources compiled back (`make`), the game's files put under other paths
//! (`copy`), emptied (`empty`), pointed at other files (`repoint`) and materials changed in place
//! (`material`). No Workshop Tools, no Source2Viewer: mm-core reads and writes the formats.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use mm_core::kv3::{Node, Value};
use mm_core::resource_compiler::{CompileJob, SourceFile};
use mm_core::vtex_build::{compile_normal, compile_rgba, is_normal, Format, Options};
use mm_core::{
    kv3, kv3_text, model_glb, model_glb_native, ntro, own_compiler, panorama_files, png_paint, resource, vpk, vsnd,
    vsnd_build, vtex_decode,
};

use crate::explain::text_of;
use crate::game::{read_file, write_file};
use crate::paks::{Game, ModFiles};
use crate::parts::{game_path, walk_files, Opts};
use crate::Out;

fn need<'a>(v: Option<&'a str>, what: &str) -> Result<&'a str, String> {
    v.filter(|s| !s.is_empty()).ok_or_else(|| format!("missing {what}"))
}

/// A compiled path as a command takes one: with or without its `_c`.
fn compiled(p: &str, has: &dyn Fn(&str) -> bool) -> String {
    let p = game_path(p);
    if !has(&p) && has(&format!("{p}_c")) {
        format!("{p}_c")
    } else {
        p
    }
}

// ---- open ----

/// The name a compiled file's source is written under, which `make` reads back to the same path.
pub fn source_name(path: &str, sound: &str) -> String {
    let bare = path.strip_suffix("_c").unwrap_or(path);
    match path.rsplit('.').next().unwrap_or("") {
        "vtex_c" => format!("{bare}.png"),
        "vsnd_c" => format!("{bare}.{sound}"),
        "vcss_c" => format!("{}.css", bare.strip_suffix(".vcss").unwrap_or(bare)),
        "vxml_c" => format!("{}.xml", bare.strip_suffix(".vxml").unwrap_or(bare)),
        "vjs_c" => format!("{}.js", bare.strip_suffix(".vjs").unwrap_or(bare)),
        "vmdl_c" => format!("{}.glb", bare.strip_suffix(".vmdl").unwrap_or(bare)),
        // read, not compiled back: `modkit material` changes one
        "vmat_c" => format!("{path}.txt"),
        _ => bare.to_string(),
    }
}

/// modkit open <path or folder>... --out <dir> [--mod <mod>] [--clips]
pub fn open(opts: &Opts, out: Out) -> Result<u8, String> {
    let dir = PathBuf::from(need(opts.text("out"), "--out <folder>")?);
    let game = Game::open(opts.text("game"))?;
    let of_mod = opts.text("mod").map(ModFiles::open).transpose()?;
    let read = |p: &str| of_mod.as_ref().and_then(|m| m.get(p).map(<[u8]>::to_vec)).or_else(|| game.read(p));
    let list: Vec<String> = match &of_mod {
        Some(m) => m.files.iter().map(|(p, _)| p.clone()).collect(),
        None => game.paths().map(String::from).collect(),
    };
    let wants: Vec<String> = opts.words.iter().map(|w| game_path(w)).collect();
    if wants.is_empty() && of_mod.is_none() {
        return Err("missing a path or folder of the game".into());
    }
    let wanted = |p: &str| {
        wants.is_empty()
            || wants.iter().any(|w| {
                p == w
                    || p.strip_suffix("_c") == Some(w)
                    || p.strip_prefix(w.trim_end_matches('/')).is_some_and(|r| r.starts_with('/'))
            })
    };
    let (mut n, mut failed) = (0, Vec::new());
    for p in list.iter().filter(|p| wanted(p)) {
        let Some(file) = read(p) else { continue };
        match opened(p, &file, &read, opts.has("clips")) {
            Ok(files) => {
                for (to, data) in files {
                    write_file(&dir.join(&to), &data)?;
                    if opts.words.len() < 4 && n < 40 {
                        tell!(out, "{to}");
                    }
                    n += 1;
                }
            }
            Err(e) => {
                write_file(&dir.join(p), &file)?;
                failed.push(format!("{p}: {e}"));
            }
        }
    }
    tell!(out, "{n} file(s) into {}", dir.display());
    if !failed.is_empty() {
        tell!(out, "left compiled:\n  {}", failed.iter().take(20).cloned().collect::<Vec<_>>().join("\n  "));
    }
    if n == 0 && failed.is_empty() {
        tell!(out, "nothing matched: try modkit find");
        return Ok(1);
    }
    Ok(0)
}

type Files = Vec<(String, Vec<u8>)>;

fn opened(path: &str, file: &[u8], read: &dyn Fn(&str) -> Option<Vec<u8>>, clips: bool) -> Result<Files, String> {
    match path.rsplit('.').next().unwrap_or("") {
        "vtex_c" => Ok(vec![(source_name(path, ""), vtex_decode::png_of(file)?)]),
        "vsnd_c" => {
            let s = vsnd::playable(file)?;
            Ok(vec![(source_name(path, if s.mime == "audio/mpeg" { "mp3" } else { "wav" }), s.bytes)])
        }
        "vmdl_c" => {
            let name = path.trim_end_matches("_c");
            let which = if clips { model_glb::Clips::All } else { model_glb::Clips::Some(vec![]) };
            let made = model_glb_native::export(file, name, read, &which, true)?;
            let folder = path.rsplit_once('/').map_or("", |(f, _)| f);
            let mut all = vec![(source_name(path, ""), made.glb)];
            all.extend(made.pictures.into_iter().map(|(n, d)| (format!("{folder}/{n}"), d)));
            Ok(all)
        }
        ext if !ext.ends_with("_c") => Ok(vec![(path.to_string(), file.to_vec())]),
        _ => Ok(vec![(source_name(path, ""), text_of(path, file).ok_or("no text in it")?.into_bytes())]),
    }
}

// ---- make ----

/// What a source in the folder becomes.
#[derive(Debug, PartialEq)]
pub enum Made {
    /// a picture under this texture's path
    Texture(String),
    /// a sound under this path
    Sound(String),
    /// one the app's compiler takes as it is
    Source,
    /// a compiled file, a movie, a text: into the mod as it is
    AsIs,
    /// read only: a material's listing, a model's glb
    Skip,
    /// what only Valve's compiler takes
    Valve,
}

pub fn made_of(rel: &str) -> Made {
    let low = rel.to_lowercase();
    if low.starts_with('_') || low.ends_with(".vmat_c.txt") || low.ends_with(".glb") {
        return Made::Skip;
    }
    if let Some(tex) = low.strip_suffix(".vtex.png") {
        return Made::Texture(format!("{tex}.vtex_c"));
    }
    for ext in [".vsnd.mp3", ".vsnd.wav"] {
        if let Some(s) = low.strip_suffix(ext) {
            return Made::Sound(format!("{s}.vsnd_c"));
        }
    }
    let ext = low.rsplit('.').next().unwrap_or("");
    match ext {
        "wav" | "mp3" => Made::Sound(format!("{}.vsnd_c", &low[..low.len() - 4])),
        "vpcf" | "vsndevts" => Made::Source,
        "css" | "xml" | "js" if low.starts_with("panorama/") => Made::Source,
        "png" if low.starts_with("panorama/images/") => Made::Texture(format!("{}_png.vtex_c", &low[..low.len() - 4])),
        "png" if low.starts_with("materials/") => Made::Texture(format!("{}.vtex_c", &low[..low.len() - 4])),
        // a model's pictures, which open writes beside its glb
        "png" | "jpg" | "psd" | "tga" | "blend" | "blend1" => Made::Skip,
        "vmdl" | "vmat" | "vtex" | "vanmgrph" | "fbx" | "dmx" => Made::Valve,
        _ => Made::AsIs,
    }
}

/// How a picture is stored: the interface's as it is, a material's block-compressed with mips.
pub fn format_for(path: &str, px: &[u8], w: u32, h: u32) -> Options {
    let mips = !path.starts_with("panorama/") && w.is_power_of_two() && h.is_power_of_two() && w >= 4 && h >= 4;
    let format = if path.starts_with("panorama/") {
        Format::Png
    } else if !mips {
        Format::Rgba8888
    } else if px.chunks(4).all(|c| c[3] == 255) {
        Format::Dxt1
    } else {
        Format::Dxt5
    };
    Options { format, mips, no_lod: !mips }
}

/// The frames of a sprite sheet, which a picture put in its place would lose.
fn has_sheet(vtex_c: &[u8]) -> bool {
    let Ok(d) = resource::data(vtex_c, "DATA", 0) else { return false };
    let u32_at = |at: usize| d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) as usize;
    let list = 32 + u32_at(32);
    (0..u32_at(36).min(16)).any(|i| u32_at(list + i * 12) == 2)
}

/// modkit make <sources> --out <dir>
pub fn make(opts: &Opts, out: Out) -> Result<u8, String> {
    let from = need(opts.word(0), "a folder of sources")?;
    let dir = PathBuf::from(need(opts.text("out"), "--out <folder>")?);
    let game = Game::open(opts.text("game"))?;
    let (mut job, mut valve, mut skipped) =
        (CompileJob { id: "modkit".into(), files: vec![], compile: vec![] }, vec![], 0);
    let mut n = 0;
    for (rel, abs) in walk_files(Path::new(&crate::game::resolve(from)))? {
        let rel = rel.to_lowercase();
        match made_of(&rel) {
            Made::Skip => skipped += 1,
            Made::Valve => valve.push(rel),
            Made::AsIs => {
                write_file(&dir.join(&rel), &read_file(&abs)?)?;
                n += 1;
            }
            Made::Texture(to) => {
                let png = read_file(&abs)?;
                let (px, w, h) = png_paint::decode_rgba(&png).map_err(|e| format!("{rel}: {e}"))?;
                if let Some(theirs) = game.read(&to) {
                    if has_sheet(&theirs) {
                        tell!(out, "warning: {to} is a sprite sheet in the game; a plain picture shows as one frame");
                    }
                }
                let o = format_for(&to, &px, w, h);
                if !to.starts_with("panorama/") && !o.mips {
                    tell!(
                        out,
                        "warning: {rel} is {w}x{h}: sides of 256, 512, 1024... give it smaller copies for far away"
                    );
                }
                let (w, h) = (w as usize, h as usize);
                let made = if to.starts_with("materials/") && is_normal(&to) {
                    compile_normal(&rel, "dota_addons/modkit", &png, &px, w, h, o.mips)?
                } else {
                    compile_rgba(&rel, "dota_addons/modkit", &png, &px, w, h, &o)?
                };
                write_file(&dir.join(&to), &made)?;
                n += 1;
            }
            Made::Sound(to) => {
                let data = read_file(&abs)?;
                write_file(
                    &dir.join(&to),
                    &vsnd_build::compile(&rel, "dota_addons/modkit", &data).map_err(|e| format!("{rel}: {e}"))?,
                )?;
                // an event's length is its longest sound's, so the events see the sounds too
                let stem = to.trim_end_matches(".vsnd_c");
                let ext = if rel.ends_with(".mp3") { "mp3" } else { "wav" };
                job.files.push(SourceFile { path: format!("{stem}.{ext}"), data });
                job.compile.push(format!("{stem}.{ext}"));
                n += 1;
            }
            Made::Source => {
                let data = read_file(&abs)?;
                if rel.ends_with(".css") {
                    let to = format!("{}.vcss_c", rel.trim_end_matches(".css"));
                    if let Some(theirs) = game.read(&to) {
                        // the game's compiled style keeps the sizes of the pictures it names
                        let css = String::from_utf8_lossy(&data);
                        let own = |p: &str| std::fs::read(dir.join(p)).ok().or_else(|| game.read(p));
                        let file = panorama_files::write_style(&theirs, &css, &|_| None, &own)
                            .map_err(|e| format!("{rel}: {e}"))?;
                        write_file(&dir.join(&to), &file)?;
                        n += 1;
                        continue;
                    }
                }
                job.files.push(SourceFile { path: rel.clone(), data });
                job.compile.push(rel);
            }
        }
    }
    let sounds = job.compile.iter().filter(|c| c.ends_with(".wav") || c.ends_with(".mp3")).count();
    if job.compile.len() > sounds {
        for e in own_compiler::compile(&job, &mut |_| {})? {
            if !e.path().ends_with(".vsnd_c") {
                write_file(&dir.join(e.path()), &e.data)?;
                n += 1;
            }
        }
    }
    tell!(out, "{n} file(s) made into {}", dir.display());
    if skipped > 0 {
        tell!(out, "{skipped} left out: listings, glb models and their pictures, names that start with _");
    }
    if !valve.is_empty() {
        tell!(out, "only Valve's compiler takes these (modkit compile <addon>):\n  {}", valve.join("\n  "));
        return Ok(1);
    }
    Ok(0)
}

// ---- copy, empty, repoint ----

/// "a -> b" lines, # for a comment.
pub fn copy_list(text: &str) -> Result<Vec<(String, String)>, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            l.split_once("->")
                .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
                .ok_or_else(|| format!("not \"from -> to\": {l}"))
        })
        .collect()
}

/// modkit copy <from> <to>... --out <dir>, or --list <file of "from -> to">
pub fn copy(opts: &Opts, out: Out) -> Result<u8, String> {
    let dir = PathBuf::from(need(opts.text("out"), "--out <folder>")?);
    let game = Game::open(opts.text("game"))?;
    let mut pairs = match opts.text("list") {
        Some(f) => copy_list(&String::from_utf8_lossy(&read_file(Path::new(f))?))?,
        None => vec![],
    };
    if let Some((from, to)) = opts.words.split_first() {
        if to.is_empty() {
            return Err("give the game's file, then the paths it goes under".into());
        }
        pairs.extend(to.iter().map(|t| (from.clone(), t.clone())));
    }
    if pairs.is_empty() {
        return Err("give the game's file, then the paths it goes under".into());
    }
    let (mut n, mut wrong) = (0, 0);
    for (from, to) in &pairs {
        let from = compiled(from, &|p| game.has(p));
        let Some(data) = game.read(&from) else {
            tell!(out, "not in the game: {from}");
            wrong += 1;
            continue;
        };
        let ext = from.rsplit('.').next().unwrap_or("");
        let mut to = game_path(to);
        if format!("{}_c", to.rsplit('.').next().unwrap_or("")) == ext {
            to += "_c";
        }
        if to.rsplit('.').next() != Some(ext) {
            tell!(out, "{from} is a {ext} and {to} is not: left out");
            wrong += 1;
            continue;
        }
        if !game.has(&to) {
            tell!(out, "warning: the game has no {to}, so nothing asks for it unless another file of the mod does");
        }
        write_file(&dir.join(&to), &data)?;
        n += 1;
    }
    tell!(out, "{n} file(s) into {}", dir.display());
    Ok(u8::from(wrong > 0))
}

const NO_PARTICLE: &str = "particles/error/null.vpcf_c";
const NO_MODEL: &str = "models/development/invisiblebox.vmdl_c";

/// The stand-in that shows or plays nothing, for a path of this kind.
fn nothing(game: &Game, path: &str) -> Result<Vec<u8>, String> {
    let of_game = |p: &str| game.read(p).ok_or_else(|| format!("no {p} in the game"));
    match path.rsplit('.').next().unwrap_or("") {
        "vpcf_c" => of_game(NO_PARTICLE),
        "vmdl_c" => of_game(NO_MODEL),
        "vsnd_c" => {
            let silent = vsnd::wav(&[0u8; 8820], 44100, 1, 16);
            vsnd_build::compile(&path.replace(".vsnd_c", ".wav"), "dota_addons/modkit", &silent)
        }
        "vtex_c" => {
            // the same size, so nothing in the interface moves
            let (w, h) =
                game.read(path).and_then(|f| vtex_decode::rgba_of(&f).ok()).map_or((4, 4), |p| (p.width, p.height));
            let px = vec![0u8; (w * h * 4) as usize];
            let png = png_paint::encode_rgba(&px, w, h)?;
            compile_rgba(
                &path.replace(".vtex_c", ".png"),
                "dota_addons/modkit",
                &png,
                &px,
                w as usize,
                h as usize,
                &format_for(path, &px, w, h),
            )
        }
        _ => Err("only particles, models, sounds and textures have an empty stand-in".into()),
    }
}

/// modkit empty <path>... --out <dir>
pub fn empty(opts: &Opts, out: Out) -> Result<u8, String> {
    let dir = PathBuf::from(need(opts.text("out"), "--out <folder>")?);
    let game = Game::open(opts.text("game"))?;
    if opts.words.is_empty() {
        return Err("missing a path of the game to empty".into());
    }
    let (mut n, mut wrong) = (0, 0);
    for w in &opts.words {
        let p = compiled(w, &|p| game.has(p));
        if !game.has(&p) {
            tell!(out, "not in the game: {p}");
            wrong += 1;
            continue;
        }
        write_file(&dir.join(&p), &nothing(&game, &p).map_err(|e| format!("{p}: {e}"))?)?;
        n += 1;
    }
    tell!(out, "{n} file(s) emptied into {}", dir.display());
    Ok(u8::from(wrong > 0))
}

/// A file's references renamed, in the containers both of Valve's compilers wrote: a KV3 file
/// names them in its tree, an older one by the id of the path, which changes with it.
pub fn repointed(file: &[u8], rename: &dyn Fn(&str) -> Option<String>) -> Result<(Vec<u8>, usize), String> {
    let say = |e: resource::ResourceError| e.to_string();
    let names = resource::references(file).map_err(say)?;
    let changed: Vec<(String, String)> =
        names.iter().filter_map(|n| rename(n).filter(|t| t != n).map(|t| (n.clone(), t))).collect();
    if changed.is_empty() {
        return Ok((file.to_vec(), 0));
    }
    let mut out = resource::renamed(file, rename);
    let data = resource::data_block(file).map_err(say)?;
    if !kv3::is_kv3(data) {
        let ids = resource::reference_ids(file).map_err(say)?;
        let swap: HashMap<[u8; 8], [u8; 8]> = ids
            .iter()
            .filter_map(|(id, name)| {
                let (_, to) = changed.iter().find(|(n, _)| n == name)?;
                Some((id.to_le_bytes(), resource::resource_id(to).to_le_bytes()))
            })
            .collect();
        let mut body = data.to_vec();
        for chunk in body.as_chunks_mut::<8>().0 {
            if let Some(to) = swap.get(chunk) {
                *chunk = *to;
            }
        }
        out = resource::replace(&out, "DATA", 0, &body).map_err(say)?;
    }
    Ok((out, changed.len()))
}

/// A path given with or without `_c`, as the game reads it.
fn compiled_name(path: &str) -> String {
    format!("{}_c", game_path(path).trim_end_matches("_c"))
}

/// A file named on the command line: one on the disk, else one of the game's.
/// A file by its path: on the disk, in the mod of --mod, in the game.
fn given(game: &Game, word: &str, of_mod: Option<&str>) -> Result<(String, Vec<u8>), String> {
    if let Some(m) = of_mod.map(ModFiles::open).transpose()? {
        let p = compiled(word, &|p| m.get(p).is_some());
        if let Some(d) = m.get(&p) {
            return Ok((p, d.to_vec()));
        }
    }
    let on_disk = Path::new(word);
    if on_disk.is_file() {
        return Ok((game_path(word), read_file(on_disk)?));
    }
    let p = compiled(word, &|p| game.has(p));
    game.read(&p).map(|d| (p.clone(), d)).ok_or_else(|| format!("no {p} on the disk or in the game"))
}

/// modkit repoint <file> <old>=<new>... [--as <path>] --out <dir>; without pairs, what it names
pub fn repoint(opts: &Opts, out: Out) -> Result<u8, String> {
    let game = Game::open(opts.text("game"))?;
    let (path, file) = given(&game, need(opts.word(0), "a compiled file")?, opts.text("mod"))?;
    let names = resource::references(&file).map_err(|e| e.to_string())?;
    if opts.words.len() < 2 {
        for n in names {
            tell!(out, "{n}");
        }
        return Ok(0);
    }
    let dir = PathBuf::from(need(opts.text("out"), "--out <folder>")?);
    let source = |p: &str| game_path(p).trim_end_matches("_c").to_string();
    let mut pairs = Vec::new();
    for w in &opts.words[1..] {
        let (a, b) = w.split_once('=').ok_or_else(|| format!("not old=new: {w}"))?;
        let (a, b) = (source(a), source(b));
        if !names.iter().any(|n| n.to_lowercase() == a) {
            return Err(format!("{path} does not name {a}; it names:\n  {}", names.join("\n  ")));
        }
        pairs.push((a, b));
    }
    let rename = |n: &str| pairs.iter().find(|(a, _)| *a == n.to_lowercase()).map(|(_, b)| b.clone());
    let (made, n) = repointed(&file, &rename)?;
    let to = opts.text("as").map_or(path, compiled_name);
    write_file(&dir.join(&to), &made)?;
    tell!(out, "{n} name(s) changed in {to}");
    Ok(0)
}

// ---- material ----

/// A material's parameters by kind: the list's name, a parameter's value.
const PARAMS: [(&str, &str); 3] =
    [("m_intParams", "m_nValue"), ("m_floatParams", "m_flValue"), ("m_vectorParams", "m_value")];
/// The value of any kind in a material compiled of late.
const ANY_VALUE: &str = "m_value";

fn param<'a>(root: &'a mut Node, list: &str, name: &str) -> Option<&'a mut Node> {
    let Value::Array { items, .. } = &mut root.get_mut(list)?.value else { return None };
    items.iter_mut().find(|i| i.get("m_name").and_then(Node::as_str) == Some(name))
}

/// Parameters of a compiled material set by name; the error lists the ones it has.
pub fn with_params(file: &[u8], sets: &[(String, Vec<f64>)]) -> Result<Vec<u8>, String> {
    let data = resource::data_block(file).map_err(|e| e.to_string())?;
    let old = !kv3::is_kv3(data);
    let mut kv = ntro::read_data(file)?;
    let mut root = kv.root.clone();
    for (name, values) in sets {
        let mut done = false;
        for (list, field) in PARAMS {
            let Some(p) = param(&mut root, list, name) else { continue };
            let field = if p.get(field).is_some() { field } else { ANY_VALUE };
            let Some(v) = p.get_mut(field) else { continue };
            let targets: Vec<&mut Node> = match &mut v.value {
                Value::Array { items, .. } => items.iter_mut().collect(),
                _ => vec![v],
            };
            if values.len() > targets.len() {
                return Err(format!("{name} takes {} number(s)", targets.len()));
            }
            for (t, x) in targets.into_iter().zip(values) {
                if !kv.set_number(t, *x).map_err(|e| e.to_string())? {
                    *t = if list == "m_intParams" { kv3_text::int(*x as i64) } else { kv3_text::double(*x) };
                }
            }
            done = true;
        }
        if !done {
            let has: Vec<String> = PARAMS
                .iter()
                .filter_map(|(l, _)| root.get(l))
                .flat_map(|l| l.items())
                .filter_map(|i| i.get("m_name").and_then(Node::as_str).map(String::from))
                .collect();
            return Err(format!("the material has no {name}; it has: {}", has.join(", ")));
        }
    }
    kv.root = root;
    let block = if old { kv.buffers[0].clone() } else { kv3::write(&kv).map_err(|e| e.to_string())? };
    resource::replace(file, "DATA", 0, &block).map_err(|e| e.to_string())
}

/// modkit material <material> [--texture g_tColor=<path>]... [--set g_flX=1[,2,3]]... [--as <path>] --out <dir>
pub fn material(opts: &Opts, out: Out) -> Result<u8, String> {
    let game = Game::open(opts.text("game"))?;
    let (path, file) = given(&game, need(opts.word(0), "a material (materials/....vmat)")?, opts.text("mod"))?;
    let kv = ntro::read_data(&file)?;
    let textures: Vec<(String, String)> = kv
        .root
        .get("m_textureParams")
        .into_iter()
        .flat_map(|l| l.items())
        .filter_map(|i| {
            Some((
                i.get("m_name")?.as_str()?.to_string(),
                i.get("m_pValue").or_else(|| i.get(ANY_VALUE))?.as_str()?.to_string(),
            ))
        })
        .collect();
    if opts.list("texture").is_empty() && opts.list("set").is_empty() && opts.text("as").is_none() {
        tell!(out, "shader {}", kv.root.get("m_shaderName").and_then(Node::as_str).unwrap_or("?"));
        for (n, t) in &textures {
            tell!(out, "  {n} = {t}");
        }
        for (list, field) in PARAMS {
            for i in kv.root.get(list).into_iter().flat_map(|l| l.items()) {
                let v = i.get(field).or_else(|| i.get(ANY_VALUE));
                let all: Vec<String> = match v.map(|v| &v.value) {
                    Some(Value::Array { items, .. }) => {
                        items.iter().filter_map(|n| kv.number_of(n)).map(|n| n.to_string()).collect()
                    }
                    _ => v.and_then(|v| kv.number_of(v)).map(|n| n.to_string()).into_iter().collect(),
                };
                tell!(out, "  {} = {}", i.get("m_name").and_then(Node::as_str).unwrap_or("?"), all.join(","));
            }
        }
        return Ok(0);
    }
    let dir = PathBuf::from(need(opts.text("out"), "--out <folder>")?);
    let mut made = file;
    let mut sets = Vec::new();
    for s in opts.list("set") {
        let (name, v) = s.split_once('=').ok_or_else(|| format!("not name=value: {s}"))?;
        let values: Result<Vec<f64>, _> = v.split(',').map(|n| n.trim().parse::<f64>()).collect();
        sets.push((name.to_string(), values.map_err(|_| format!("not numbers: {v}"))?));
    }
    if !sets.is_empty() {
        made = with_params(&made, &sets)?;
    }
    let mut pairs = Vec::new();
    for t in opts.list("texture") {
        let (name, to) = t.split_once('=').ok_or_else(|| format!("not name=texture: {t}"))?;
        let from = textures.iter().find(|(n, _)| n == name).map(|(_, p)| p.to_lowercase());
        let from = from.ok_or_else(|| {
            format!(
                "the material has no {name}; it has: {}",
                textures.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
            )
        })?;
        let to = game_path(to);
        let to = to.trim_end_matches("_c");
        if !to.ends_with(".vtex") {
            return Err(format!("{to}: a material names a texture, ....vtex"));
        }
        for (other, _) in textures.iter().filter(|(n, p)| n != name && p.to_lowercase() == from) {
            tell!(out, "note: {other} uses the same picture and changes with it");
        }
        pairs.push((from, to.to_string()));
    }
    if !pairs.is_empty() {
        made = repointed(&made, &|n| pairs.iter().find(|(a, _)| *a == n.to_lowercase()).map(|(_, b)| b.clone()))?.0;
    }
    let to = opts.text("as").map_or(path, compiled_name);
    let to = if to.ends_with(".vmat") { to + "_c" } else { to };
    write_file(&dir.join(&to), &made)?;
    tell!(out, "{to}: {} picture(s), {} parameter(s)", pairs.len(), sets.len());
    Ok(0)
}

// ---- background ----

/// modkit background <movie.webm> --out <mod.vpk> [--dim 0.3] [--blur 0]
pub fn background(opts: &Opts, out: Out) -> Result<u8, String> {
    let movie = read_file(Path::new(need(opts.word(0), "a WebM movie (VP8 or VP9, up to 20 MB)")?))?;
    let file = need(opts.text("out"), "--out <mod.vpk>")?;
    let game = Game::open(opts.text("game"))?;
    let num = |k: &str| opts.text(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let look = mm_core::menu_background::Look { dim: num("dim"), blur: num("blur") };
    let built = mm_core::menu_background::build_background(&|p| Ok(game.read(p)), &movie, look)?;
    write_file(Path::new(file), &built)?;
    tell!(out, "{} file(s): {file}", vpk::list_paths(&built).map_err(|e| e.to_string())?.len());
    Ok(0)
}
