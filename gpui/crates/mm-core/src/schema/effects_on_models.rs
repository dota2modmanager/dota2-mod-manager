//! An effect the person added to an item, under the item table. Such an effect starts on the item's
//! surface, and Dota finds the surface by the model's hitboxes, which few items have: hung on by the
//! table's line alone it was drawn nowhere (photos of the hero page, 2026-12-26). So it goes in as it
//! does without the table (item_files.rs): the model gets boxes over its surface and carries the
//! effect itself, and the item's line only keeps it a model of its own in a match, where Dota joins
//! the items to the hero and drops what their models carry.

use std::collections::{HashMap, HashSet};

use crate::item_builder::{set_scalar_field, set_visuals_block};
use crate::item_builder_everyone::SchemaPatch;
use crate::item_files::worn_model;
use crate::kv::{self, latin1, KvError};
use crate::schema_build::TablePatch;
use crate::vpk::{entry_at, Entry};

/// The visuals without the lines that hang the effects `gone` (lowercase) on the item.
fn without_effects(visuals: &[u8], gone: &HashSet<String>) -> Result<Vec<u8>, KvError> {
    let mut cut: Vec<(usize, usize)> = Vec::new();
    for c in kv::children(visuals, kv::block_bounds(visuals, 0)?)? {
        let Some(body) = c.body else { continue };
        let fields = kv::children(visuals, body)?;
        let field = |key: &str| {
            fields
                .iter()
                .find(|f| f.key.eq_ignore_ascii_case(key.as_bytes()))
                .and_then(|f| f.value)
                .map(|v| latin1(v).to_lowercase())
        };
        if field("type").as_deref() == Some("particle_create") && field("modifier").is_some_and(|m| gone.contains(&m)) {
            cut.push((c.start, c.end));
        }
    }
    let mut out = visuals.to_vec();
    for (start, end) in cut.into_iter().rev() {
        out.drain(start..end);
    }
    Ok(out)
}

/// The effects added to the picks of `built` put into their models: `list` holds the same picks, as
/// they go into the table. A pick whose model takes no boxes, or whose effect goes on the whole hero,
/// stays as it is.
pub fn put_on_models(
    list: &mut [SchemaPatch],
    built: &[TablePatch],
    beneath: &[Entry],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<(), String> {
    for (patch, pick) in list.iter_mut().zip(built) {
        let added = pick.added.iter().flatten().filter(|s| !crate::item_in_body::on_hero(s));
        let added: Vec<String> = added.cloned().collect();
        let Some(own) = pick.own.as_deref().filter(|o| !o.is_empty() && !added.is_empty()) else { continue };
        if pick.item != Some(true) {
            continue;
        }
        let at = own.to_lowercase();
        let place = patch.assets.iter().position(|e| e.path().to_lowercase() == at);
        let model = place
            .map(|i| patch.assets[i].data.to_vec())
            .or_else(|| beneath.iter().find(|e| e.path().to_lowercase() == at).map(|e| e.data.to_vec()))
            .or_else(|| read(&at));
        let Some(model) = model else { continue };
        let scope = crate::particle_surface::item_scope(&crate::item_in_body::pick_token(&patch.id, &at));
        if crate::model_hitboxes::with_surface_hitboxes(&model, &[&scope.set]).is_none() {
            continue;
        }
        let mut files: HashMap<String, Vec<u8>> = HashMap::new();
        let mut roots = Vec::new();
        for system in &added {
            let mut read = |p: &str| read(p);
            match crate::particle_surface::surface_system_in(&mut read, system, &scope)? {
                Some((root, copies)) => {
                    files.extend(copies);
                    roots.push(root);
                }
                None => roots.push(system.clone()),
            }
        }
        let refs: Vec<&str> = roots.iter().map(String::as_str).collect();
        let Some(worn) = worn_model(&model, 0.0, &refs, &scope.set) else { continue };
        let gone = added.iter().map(|s| s.to_lowercase()).collect();
        let visuals = crate::item_builder::item_visuals(&patch.block, 0).map_err(|e| e.to_string())?;
        let Some(visuals) = visuals else { continue };
        let visuals = without_effects(&visuals, &gone)
            .and_then(|v| set_scalar_field(&v, "skip_model_combine", "1"))
            .and_then(|v| set_visuals_block(&patch.block, &v));
        patch.block = visuals.map_err(|e| e.to_string())?;
        let worn = entry_at(own, worn.into());
        match place {
            Some(i) => patch.assets[i] = worn,
            None => patch.assets.push(worn),
        }
        patch.assets.extend(files.into_iter().map(|(p, d)| entry_at(&p, d.into())));
    }
    Ok(())
}
