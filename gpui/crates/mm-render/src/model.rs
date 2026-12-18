//! A compiled model as the GPU wants it. The reader lives in mm-core (`source2::model`), since the
//! GLB export reads the same files; this module keeps the old path for the renderer.

pub use mm_core::source2::model::*;

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::source2::face::Face;
    

    /// What a vertex asks for and the mesh does not have: a bone with some weight in it.
    fn lost_bone(mesh: &Mesh, bones: usize) -> bool {
        mesh.vertex_buffers.iter().any(|vb| {
            let field = |name: &str| vb.fields.iter().find(|f| f.semantic.eq_ignore_ascii_case(name));
            let Some(index) = field("BLENDINDICES").filter(|f| f.dxgi == 30) else { return false };
            let weight = field("BLENDWEIGHT").or_else(|| field("BLENDWEIGHTS"));
            vb.data.chunks(vb.stride as usize).take(vb.count).any(|v| {
                (0..4).any(|k| {
                    let used = weight.map_or(k == 0, |w| v[w.offset as usize + k] > 0);
                    let bone = mesh.bones.get(usize::from(v[index.offset as usize + k]));
                    used && bones > 0 && bone.is_none()
                })
            })
        })
    }

    /// Every NTRO sample mod under `MM_TEST_NTRO`: every `.vmdl_c`, `.vmesh_c`, `.vagrp_c`, `.vmorf_c`.
    #[test]
    #[ignore]
    fn ntro_samples_read_models_meshes_and_clips() {
        let Ok(root) = std::env::var("MM_TEST_NTRO") else { return };
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.push(p);
                }
            }
        }
        let mut mods: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        mods.sort();
        for mdir in mods {
            let name = mdir.file_name().unwrap().to_string_lossy().to_string();
            let mut files = Vec::new();
            walk(&mdir, &mut files);
            files.sort();
            let read = |rel: &str| std::fs::read(mdir.join(rel)).ok();
            let (mut vmdls, mut meshes, mut ext_refs, mut bones, mut clips, mut faces) = (0, 0, 0, 0, 0, 0);
            let (mut zero_len, mut zero_wt, mut bad_draw, mut bad_bone) = (0, 0, 0, 0);
            for p in &files {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                let bytes = std::fs::read(p).unwrap();
                match ext {
                    "vmdl_c" => {
                        let m = Model::read_with(&bytes, read).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                        let anims = crate::animation::Animations::read_with(&bytes, read)
                            .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                        let _cloth = crate::cloth::Cloth::read_with(&bytes, &m.bones, read)
                            .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                        for mesh in &m.meshes {
                            let short = mesh.draws.iter().any(|d| {
                                let end = (d.first_index + d.index_count) as usize;
                                mesh.index_buffers.get(d.index_buffer).is_none_or(|ib| end * ib.width > ib.data.len())
                            });
                            if short {
                                bad_draw += 1;
                            }
                            if lost_bone(mesh, m.bones.len()) {
                                bad_bone += 1;
                            }
                            let skinned = mesh
                                .vertex_buffers
                                .iter()
                                .flat_map(|vb| &vb.fields)
                                .any(|f| f.semantic.eq_ignore_ascii_case("BLENDINDICES"));
                            if skinned && mesh.weights == 0 {
                                zero_wt += 1;
                            }
                        }
                        vmdls += 1;
                        meshes += m.meshes.len();
                        ext_refs += m.outside.iter().filter(|s| !s.is_empty()).count();
                        bones += m.bones.len();
                        faces += m.meshes.iter().filter(|x| x.face.is_some()).count();
                        for a in &anims {
                            clips += a.clips.len();
                            for c in &a.clips {
                                if c.frames == 0 || c.fps <= 0.0 {
                                    zero_len += 1;
                                }
                                let _ = a.stand(c, 0.0);
                            }
                        }
                    }
                    "vmesh_c" => {
                        let mesh = Mesh::read(&bytes).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                        assert!(!mesh.vertex_buffers.is_empty(), "{}: no vertex buffers", p.display());
                    }
                    "vmorf_c" => {
                        let face = Face::read_file(&bytes).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                        assert!(!face.controllers.is_empty(), "{}: no controllers", p.display());
                    }
                    _ => {}
                }
            }
            assert_eq!(zero_len, 0, "{name}: clips with zero length");
            assert_eq!(bad_draw, 0, "{name}: draw past index buffer");
            assert_eq!(bad_bone, 0, "{name}: lost bone");
            assert_eq!(zero_wt, 0, "{name}: skinned mesh without bone weights");
            println!("| {name} | {vmdls} | {meshes} (refs:{ext_refs}) | {bones} | {clips} | {faces} |");
        }
    }
}
