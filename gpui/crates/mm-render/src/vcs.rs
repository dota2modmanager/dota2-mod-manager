//! A shader variant out of the game's `.vcs` files.
//!
//! A `.vcs` is a Source 2 resource whose DATA lists the switches ("combos") a shader was compiled
//! for, followed by zstd frames of SPIR-V. A variant's number is the sum of each switch's value
//! times its weight: the static number picks a frame, the dynamic one a shader inside it. The
//! frames are packed against a dictionary that only materialsystem2.dll holds.

use std::io::Read;

use mm_core::kv3;
use mm_core::resource;
use ruzstd::decoding::{Dictionary, FrameDecoder, StreamingDecoder};

use crate::states::States;
use crate::tables::{self, err, Combo, Fields, Place, Rule, Variable};
use crate::{Error, Result};

const ZSTD_FRAME: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
const ZSTD_DICTIONARY: [u8; 4] = [0x37, 0xa4, 0x30, 0xec];
const DICTIONARY_SIZE: usize = 65536;
/// Ahead of each frame: the packing (-5 for zstd with the dictionary), the size unpacked and packed.
const FRAME_HEADER: usize = 12;
const SPIRV_MAGIC: u32 = 0x0723_0203;

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    match b.get(at..at.saturating_add(4)) {
        Some(s) => Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]])),
        None => err("read past the end"),
    }
}

/// The id of the dictionary a zstd frame was packed against, 0 for none.
fn frame_dictionary(frame: &[u8]) -> u32 {
    let Some(&d) = frame.get(4) else { return 0 };
    let at = if d & 0x20 != 0 { 5 } else { 6 };
    let n = [0, 1, 2, 4][(d & 3) as usize];
    frame.get(at..at + n).map_or(0, |b| b.iter().rev().fold(0, |v, &x| v << 8 | u32::from(x)))
}

/// The dictionary with that id out of `materialsystem2.dll`, the only copy of it in the game.
fn find_dictionary(dll: &[u8], id: u32) -> Option<&[u8]> {
    let mut head = ZSTD_DICTIONARY.to_vec();
    head.extend(id.to_le_bytes());
    let at = dll.windows(8).position(|w| w == head)?;
    dll.get(at..at + DICTIONARY_SIZE)
}

/// A shader file with its metadata read, and the dictionary its variants are packed against.
pub struct ShaderFile {
    file: Vec<u8>,
    dictionary: Vec<u8>,
    /// Where the compiled shaders start: the metadata counts from there.
    frames: usize,
    static_combos: Vec<Combo>,
    dynamic_combos: Vec<Combo>,
    rules: Vec<Rule>,
    variables: Vec<Variable>,
    static_ids: Vec<i64>,
    variants: Vec<Variant>,
    chunks: Vec<Chunk>,
    signatures: Vec<Vec<Input>>,
    states: Option<States>,
}

struct Variant {
    constants: usize,
    places: Vec<Place>,
    chunk: usize,
    dynamic_ids: Vec<i64>,
    index: Vec<i64>,
    signatures: Vec<i64>,
}

/// What a vertex shader takes of a vertex, by the name and number the mesh files use.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub semantic: String,
    pub index: u32,
}

/// One variant of a shader: its code, how many bytes its constants take and where its variables are.
pub struct Compiled<'a> {
    /// In the order of the list in the file, which is by name and says nothing of the locations.
    pub inputs: &'a [Input],
    pub spirv: Vec<u32>,
    pub constants: usize,
    pub places: &'a [Place],
}

struct Chunk {
    at: usize,
    size: usize,
    inner: Vec<usize>,
}

impl ShaderFile {
    /// `material_system` is the player's own `bin/win64/materialsystem2.dll`.
    pub fn read(file: Vec<u8>, material_system: &[u8]) -> Result<ShaderFile> {
        ShaderFile::read_with(file, material_system, false)
    }

    /// With `states`, the states of its variants too.
    pub fn read_with(file: Vec<u8>, material_system: &[u8], states: bool) -> Result<ShaderFile> {
        let data = resource::data_block(&file).map_err(|e| Error::Shader(e.to_string()))?;
        let kv = kv3::read(data).map_err(|e| Error::Shader(format!("{e:?}")))?;
        let root = Fields { kv: &kv, node: &kv.root };
        let variants = root
            .list("m_staticComboData")?
            .map(|v| {
                let all = v.child("m_allVars").map_or(Vec::new(), |a| a.numbers("m_indexAndRegisterOffsetArray"));
                Ok(Variant {
                    constants: v.number("m_nConstantBufferSize")? as usize,
                    places: all.into_iter().map(Place::unpack).collect(),
                    chunk: v.number("m_nByteCodeDataIdx")? as usize,
                    dynamic_ids: v.numbers("m_dynamicComboIDs"),
                    index: v.numbers("m_byteCodeIndex"),
                    signatures: v.numbers("m_vsInputSignatureIndexArray"),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let chunks = root
            .list("m_byteCodeData")?
            .map(|c| {
                Ok(Chunk {
                    at: c.number("m_nOffs")? as usize,
                    size: c.number("m_nSize")? as usize,
                    inner: c.numbers("m_offs").into_iter().map(|x| x as usize).collect(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let static_combos = tables::combos(root, "m_staticComboArray")?;
        let dynamic_combos = tables::combos(root, "m_dynamicComboArray")?;
        let mut rules = tables::rules(root, "m_staticComboRuleArray", &static_combos, &dynamic_combos)?;
        rules.extend(tables::rules(root, "m_dynamicComboRuleArray", &static_combos, &dynamic_combos)?);
        let variables = tables::variables(root)?;
        let static_ids = root.numbers("m_staticComboIDs");
        let signatures = tables::signatures(root);
        let states = if states { Some(States::read(root)?) } else { None };

        let end = u32_at(&file, 0)? as usize;
        let id = match file.get(end + FRAME_HEADER..) {
            Some(b) if b.starts_with(&ZSTD_FRAME) => frame_dictionary(b),
            _ => return err("no compiled shaders after the metadata"),
        };
        let Some(dictionary) = find_dictionary(material_system, id) else {
            return err(format!("no zstd dictionary {id} in materialsystem2.dll"));
        };
        let dictionary = dictionary.to_vec();
        Ok(ShaderFile {
            file,
            dictionary,
            frames: end,
            static_combos,
            dynamic_combos,
            rules,
            variables,
            static_ids,
            variants,
            chunks,
            signatures,
            states,
        })
    }

    pub fn take_states(&mut self) -> Option<States> {
        self.states.take()
    }

    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    /// The switches as the game would set them: `wanted` answers for each one, and the shader's own
    /// rules turn off what does not go together.
    pub fn switches(&self, wanted: impl Fn(&Combo) -> i64) -> Vec<(&str, i64)> {
        tables::switches(&self.static_combos, &self.dynamic_combos, &self.rules, wanted)
    }

    /// The variant with these switches; one not named is at its lowest value.
    pub fn compiled(&self, switches: &[(&str, i64)]) -> Result<Compiled<'_>> {
        for (name, value) in switches {
            let known = self.static_combos.iter().chain(&self.dynamic_combos).find(|c| c.name == *name);
            match known {
                Some(c) if (c.min..=c.max).contains(value) => {}
                Some(c) => return err(format!("{name} goes from {} to {}", c.min, c.max)),
                None => {
                    let all = self.static_combos.iter().chain(&self.dynamic_combos);
                    let all = all.map(|c| format!("{}={}..{}", c.name, c.min, c.max)).collect::<Vec<_>>();
                    return err(format!("no switch {name}, only {}", all.join(" ")));
                }
            }
        }
        let (fixed, dynamic) =
            (tables::number(&self.static_combos, switches), tables::number(&self.dynamic_combos, switches));
        let found = self.static_ids.iter().position(|&x| x == fixed).and_then(|i| self.variants.get(i));
        let Some(variant) = found else { return err(format!("static variant {fixed} was never compiled")) };
        let slot = tables::slot(&variant.dynamic_ids, dynamic);
        let signature = slot.and_then(|s| variant.signatures.get(s)).and_then(|&i| usize::try_from(i).ok());
        let inputs = signature.and_then(|i| self.signatures.get(i)).map_or(&[][..], Vec::as_slice);
        let index = slot.and_then(|s| variant.index.get(s)).and_then(|&i| usize::try_from(i).ok());
        let Some(index) = index else { return err(format!("dynamic variant {dynamic} was never compiled")) };
        let Some(chunk) = self.chunks.get(variant.chunk) else { return err("no such byte code") };

        let frame = self.unpack(chunk)?;
        let Some(&at) = chunk.inner.get(index) else { return err("no such shader in the frame") };
        // kind, length, SPIR-V, then the names of the constants, which nothing here reads yet
        let size = u32_at(&frame, at + 4)? as usize;
        let Some(code) = frame.get(at + 8..at + 8 + size) else { return err("the shader runs past its frame") };
        let words: Vec<u32> = code.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
        if words.first() != Some(&SPIRV_MAGIC) {
            return err("not SPIR-V: is this a shader of the Vulkan add-on?");
        }
        Ok(Compiled { inputs, spirv: words, constants: variant.constants, places: &variant.places })
    }

    fn unpack(&self, chunk: &Chunk) -> Result<Vec<u8>> {
        let at = self.frames.saturating_add(chunk.at);
        let Some(packed) = self.file.get(at.saturating_add(FRAME_HEADER)..at.saturating_add(chunk.size)) else {
            return err("the byte code runs past the file");
        };
        let mut decoder = FrameDecoder::new();
        let dictionary = Dictionary::decode_dict(&self.dictionary).map_err(|e| Error::Shader(e.to_string()))?;
        decoder.add_dict(dictionary).map_err(|e| Error::Shader(e.to_string()))?;
        let mut out = Vec::new();
        StreamingDecoder::new_with_decoder(packed, decoder)
            .map_err(|e| Error::Shader(e.to_string()))?
            .read_to_end(&mut out)
            .map_err(|e| Error::Shader(e.to_string()))?;
        Ok(out)
    }
}

/// The names of the material's switches (`F_...`) in the order the other files count them, out of
/// the shader's `_features.vcs`.
pub fn features(file: &[u8]) -> Result<Vec<String>> {
    let data = resource::data_block(file).map_err(|e| Error::Shader(e.to_string()))?;
    let kv = kv3::read(data).map_err(|e| Error::Shader(format!("{e:?}")))?;
    let root = Fields { kv: &kv, node: &kv.root };
    let all = tables::combos(root.child("m_programData").unwrap_or(root), "m_staticComboArray")?;
    Ok(all.into_iter().map(|c| c.name).collect())
}

/// Whether the shader draws things that stand in the scene: one for the whole screen (the fog of war,
/// a blur) has the mode `Default` alone, and the game shows nothing where a mesh is given it. Mods
/// take things off the map so: every material of theirs becomes an empty one of `dota_fow.vfx`.
pub fn in_scene(file: &[u8]) -> Result<bool> {
    let data = resource::data_block(file).map_err(|e| Error::Shader(e.to_string()))?;
    let kv = kv3::read(data).map_err(|e| Error::Shader(format!("{e:?}")))?;
    let root = Fields { kv: &kv, node: &kv.root };
    let modes: Vec<&str> = root.list("m_modeArray")?.map(|m| m.text("m_szName")).collect();
    Ok(modes.is_empty() || modes.iter().any(|m| matches!(*m, "DotaForward" | "Depth")))
}

/// The states of a shader's variants out of its `_psrs.vcs`, a file of them alone.
pub fn states(file: &[u8]) -> Result<States> {
    let data = resource::data_block(file).map_err(|e| Error::Shader(e.to_string()))?;
    let kv = kv3::read(data).map_err(|e| Error::Shader(format!("{e:?}")))?;
    States::read(Fields { kv: &kv, node: &kv.root })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_is_found_by_its_id() {
        let mut dll = vec![7u8; 100];
        for id in [5u32, 626_914_146] {
            dll.extend(ZSTD_DICTIONARY);
            dll.extend(id.to_le_bytes());
            dll.extend(vec![id as u8; DICTIONARY_SIZE]);
        }
        let d = find_dictionary(&dll, 626_914_146).unwrap();
        assert_eq!((d.len(), d[8]), (DICTIONARY_SIZE, 626_914_146u32 as u8));
        assert!(find_dictionary(&dll, 6).is_none());
    }

    /// On the player's own files: a mod gives the fish of Tidehunter's diving helmet the shader of
    /// the fog of war, and drawn as a mesh it filled the whole picture with white.
    #[test]
    fn a_shader_for_the_whole_screen_is_told_from_one_of_the_scene() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let pak = mm_core::vpk::Index::open(&std::path::Path::new(&game).join("dota/shaders_vulkan_dir.vpk")).unwrap();
        let of = |name| in_scene(&pak.read(&format!("shaders/vfx/{name}_vulkan_50_features.vcs")).unwrap().unwrap()).unwrap();
        for name in ["hero", "global_lit_simple", "spritecard", "cables", "refract", "crystal"] {
            assert!(of(name), "{name}");
        }
        for name in ["dota_fow", "blur_cs"] {
            assert!(!of(name), "{name}");
        }
    }

    #[test]
    fn frame_header_names_its_dictionary() {
        assert_eq!(frame_dictionary(&[0x28, 0xb5, 0x2f, 0xfd, 0x23, 0xe2, 0xe7, 0x5d, 0x25]), 0x255d_e7e2);
        assert_eq!(frame_dictionary(&[0x28, 0xb5, 0x2f, 0xfd, 0x03, 0x58, 1, 2, 0, 0]), 0x201);
        assert_eq!(frame_dictionary(&[0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x58]), 0);
    }

    /// On the player's own files (MM_TEST_GAME, the folder `game`): the variant the game draws
    /// Tidehunter's items with, found by RenderDoc on 2026-12-12.
    #[test]
    fn hero_shader_from_the_game() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let game = std::path::Path::new(&game);
        let pak = mm_core::vpk::Index::open(&game.join("dota/shaders_vulkan_dir.vpk")).unwrap();
        let file = pak.read("shaders/vfx/hero_vulkan_50_vs.vcs").unwrap().unwrap();
        let dll = std::fs::read(game.join("bin/win64/materialsystem2.dll")).unwrap();
        let shader = ShaderFile::read(file, &dll).unwrap();
        let on = [
            ("S_MODE_FORWARD", 1),
            ("S_SHADER_QUALITY", 1),
            ("S_USE_STATUS_EFFECTS_PROXY", 1),
            ("D_BLEND_WEIGHT_COUNT", 4),
            ("D_COMPRESSED_NORMALS_AND_TANGENTS", 1),
        ];
        assert_eq!(shader.compiled(&on).unwrap().spirv.len(), 9704 / 4);
        assert!(shader.compiled(&[("S_NO_SUCH", 1)]).is_err());
    }
}
