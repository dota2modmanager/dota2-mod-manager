//! The parts of Dota 2 Mod Manager that read and write the game's files, rewritten from the
//! TypeScript core the repository held until tag v3.8.0. "The TypeScript" in a comment means
//! that core: what it wrote to disk older copies still read, so the Rust keeps its formats. How a
//! module came to be is in the tag: `git show v3.8.0:src/patcher.ts`.

// The crate's public API is what the shell (src-tauri), mm-cli and the tests in tests/ call, and
// nothing more: everything else is crate-private, so rustc reports code nobody calls. A module the
// shell needs moves from `pub(crate) use` to `pub use` below.
/// `eprintln!` that never panics. A copy started from a desktop menu on Linux, or with its console
/// detached, can have a closed stderr; `eprintln!` then panics with "failed printing to stderr"
/// and takes the window down over a line nobody would read.
#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => {{
        use ::std::io::Write as _;
        let _ = ::std::writeln!(::std::io::stderr(), $($arg)*);
    }};
}

pub(crate) mod app;
pub(crate) mod arcana;
pub(crate) mod catalog;
pub(crate) mod formats;
pub(crate) mod game;
pub(crate) mod install;
pub(crate) mod item_builder;
pub(crate) mod looks;
pub(crate) mod models;
pub mod owner;
pub(crate) mod presets;
pub mod schema;
pub mod source2;
pub(crate) mod tools;
pub(crate) mod util;

// Every module keeps the path it had before the folders: crate::kv, mm_core::vpk.
pub(crate) use app::{
    app_log, diagnostics, discord_auth, discord_presence, disk_space, folder_size, left_behind, notice_text,
    presence_status, report_privacy, settings, settings_view, support_prompt, telemetry, ui_lang, usage_stats,
};
pub(crate) use app::{update_feed, update_http};
pub use app::{
    app_files, app_info, cli, crash_log, host_env, i18n, main_window, media_plugins, mod_doctor, portable_update, tray,
    update_fetch, update_install, updater, write_jail,
};
/// For the tests' own settings, which have answered this edition of the window.
pub use app::support_prompt::EDITION as SUPPORT_EDITION;
pub use arcana::build_arcana;
pub use arcana::{arcana_notes, game_base, gem_colors};
pub(crate) use arcana::{
    arcana_bases, arcana_service, emblem_ring, persona_base_effects, rank_look,
    rank_look_service,
};
pub use catalog::{beta, catalog_signature, deep_links, manifest, net_fetch, preview_cache, remote_config};
pub(crate) use catalog::{
    download_stats, event_game, event_gift, event_rewards, event_road, feature_gate, fingerprints, icon_match,
    mod_preview, mod_preview_pick, mod_sounds, net_mirrors, patch_impact, service_kept, service_rest, social,
    submissions, wiki_icons,
};
pub use catalog::{Catalog, RAW_BASE};
pub use formats::{cursor_files, font_file};
pub(crate) use formats::{picture_shrink, png_strip};
pub use formats::glb_embed;
pub use formats::{panorama_files, panorama_layout, png_paint, 
    kv, kv3, kv3_text, lz4, material, meshopt, ntro, pak_stamp, resource, safe_zip, vpk, vpk_analyze, vpk_pack, vpk_shared, vsnd, vsnd_build, vtex, vtex_build, vtex_decode,
};
pub use game::game_icons::looks_without_pictures;
pub(crate) use game::{
    autoexec_line, fatal_error, game_icons, game_repair, game_upkeep, gsi, hero_grid, hero_numbers, minify, particle_check,
    patch_watch,
    stale_interface, steam_appstate, terrain_age, tree_hitboxes, update_impact, video_settings,
    worn_in_dota,
};
pub use game::{
    game_watch, gameinfo_convars, gamelang, hero_names, patcher, patcher_gameinfo, patcher_signatures, steam, wallpaper_engine,
};
pub(crate) use install::{
    adopt, atomic_file, generated_pak, import, import_url, installer_downloads, installer_files, installer_folder, installer_slots,
    installer_write, library, mod_id, mod_update, mods_listing, overlays, remove_everything, slot_zones,
};
pub use install::{file_tx, installer, installer_repack, mod_parts, uninstall};
pub use item_builder::ability_sounds::{events_file as sound_events_file, GAME_SOUNDS, LOUDEST as LOUDEST_SOUND};
pub use item_builder::{item_effect_patch, PICTURES_ONLY};
pub(crate) use item_builder::{
    ability_icons, ability_icons_service, ability_sounds, ability_sounds_service, announcer_voice, cosmetic_names, empty_slot,
    item_builder_ability_fx, item_builder_donor, item_builder_effects, item_builder_everyone,
    item_builder_everyone_budget, item_builder_fx_first, item_builder_fx_patch, item_builder_kinetic,
    item_builder_personas, item_builder_worth,
    item_portraits, item_sounds, stock_props,
};
pub use item_builder::{
    hero_pedestals, item_builder_assets, item_builder_details, item_builder_refits, item_builder_sets, item_builder_slots,
    item_builder_styles, item_skin,
    item_visuals, unusual_effects,
};
pub use looks::{cursor_maker, own_font};
pub(crate) use looks::{
    ability_texts, background_fit, chat_wheel_fit, cursors, effect_edit, effect_edit_service, effect_finder, fx_in_use, ground_build,
    ground_facets, hero_faces, hero_paint_parts, hero_portrait_service, highground, hud_repatch, hud_scale,
    hud_scale_service, icon_paint, item_icons, map_base, map_build, map_decor, map_grass, map_ground, map_layers, map_light, map_line_style,
    map_looks_service, map_make, map_marks, map_mod_trees, map_optimize, map_overlays, map_pose, map_scene, map_swaps,
    menu_background_service, menu_panels, own_music, own_music_service,
    pumpkin, recolor_layers, recolor_modes, shuffle_roll, shuffle_state, shuffle_undo,
};
pub use looks::menu_background::{self, webm_problem};
pub use looks::own_music::song_kind;
pub use looks::own_music_service::MAX_SONG;
pub use looks::{hero_paint_service, paint_art, paint_recipe, recolor, tower_looks, tree_sets, ward_rings};
pub use models::loadout_pedestal::CONFIG as SEWN_PEDESTAL;
pub use schema::match_hold::MAX_PLAN_HEROES;
pub use models::model_bodygroups::hidden_meshes;
pub(crate) use models::{
    courier_models, hero_particle_styles, hero_preview_picks,
    loadout_pedestal, loadout_resources, mod_look, mod_props, model_attachments, model_bodygroups, model_combine,
    map_world_native, model_cloth, model_merge, model_parts, model_scale, model_sequences, model_skin,
    model_snapshot_fallback, model_style_meshes, particle_snapshot, razor_crest_preview, unit_look_files, worn_mods,
};
pub use models::mod_props::PROPS as MODEL_CATEGORIES;
pub use models::{model_glb, model_glb_native};
pub use models::{
    hero_abilities, hero_backdrop, hero_companions, hero_preview, hero_preview_fx, hero_preview_prefetch, hero_preview_staged, hero_showcase, loadout_material, loadout_sheet, model_hitboxes,
    model_loadout, model_particles, particle_spec, particle_points, particle_surface,
};
pub use owner::{
    calls, channel_args, owner_links, owner_match, owner_mod_look, owner_presence, owner_preview3d, owner_rest, owner_start,
    owner_uninstall,
    owner_update, owner_watch,
};
pub(crate) use owner::{
    large_answer, owner_app, owner_bisect, owner_compiler, owner_creator, owner_event, owner_foreign, owner_game,
    owner_library, owner_mod_sounds, owner_mods, owner_packs, owner_pictures, owner_presets,
    owner_profile, owner_settings, owner_social, owner_studios, owner_support, owner_tools,
};
pub(crate) use presets::{community_presets, preset_install, preset_link, preset_plan, preset_share, presets_service, shuffle_preset};
pub(crate) use schema::{
    build_undo, item_in_body, item_replacement, match_hold,
    schema_cosmetics, schema_harvest, schema_pick_many,
};
pub use schema::{item_files, item_files_service, schema_build, schema_deploy, schema_merge, schema_service};
pub use tools::ffmpeg::wav_seconds;
pub use tools::toolchain;
pub use tools::{own_compiler, resource_compiler};
pub(crate) use tools::{creator, run_process, wine, workshop_tools};
#[cfg(test)]
pub(crate) use tools::vrf;
pub(crate) use util::memo;
pub use util::{data, js};
