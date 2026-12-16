mod card;
mod ed_cursor;
mod ed_effects;
mod ed_hud;
mod ed_icons;
mod ed_portraits;
mod ed_sounds;
mod catalog;
mod hero3d;
mod hero3d_model;
mod stage3d;
mod thumb3d;
mod home;
mod item_gems_pane;
mod item_looks_pane;
mod item_pedestal;
mod item_slot;
mod items;
mod lib_menu;
mod lib_banners;
mod lib_data;
mod lib_thumbs;
mod lib_info;
mod lib_parts;
mod lib_pick;
mod lib_select;
pub use lib_menu::labels_from;
mod mod_window;
mod mod_window_actions;
mod mod_window_info;
mod mod_window_view;
pub mod creator;
mod creator_draft;
mod creator_extra;
pub mod mod_patch;
pub mod custom_packs;
mod creator_lists;
mod creator_model;
mod event;
mod event_games;
mod event_model;
mod event_play;
mod event_snow;
mod event_reveal;
pub use event::EventUi;
pub mod my_mods;
mod pad;
mod person;
mod presets;
mod preset_community;
mod preset_inside;
mod preset_menu;
mod preset_share;
mod preset_table;
pub use preset_share::PresetUi;
mod profile;
mod profile_badges;
mod profile_moderation;
mod profile_privacy;
mod profile_works;
pub use profile::ProfileState;
mod settings;
mod settings_downloads;
mod settings_game;
mod settings_help;
mod settings_look;
mod settings_privacy;
mod settings_tools;
pub mod studio;
mod studio_arcana;
mod studio_background;
mod studio_grids;
mod studio_media;
mod studio_match;
mod studio_music;
mod studio_rank;
pub use settings::SettingsUi;
pub mod widgets;

use gpui::{div, prelude::*, px, Div};

pub use catalog::{CatalogView, ListHead};
pub use home::HomeData;
pub use hero3d::Hero3d;
pub use stage3d::ModStage;
pub use thumb3d::Thumb;
pub use items::{noimg, ItemView, ItemsUi};

/// tokens.css `--rail-w`
pub const RAIL_W: f32 = 218.;
pub use mod_window::{forget_cards, note_card_bounds, ModWindow};
pub use mod_window_info::ModWindowInfo;

use crate::theme::*;

/// A tab whose page has not been ported to GPUI yet.
pub fn not_ported(name: &str) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .child(div().text_size(px(26.)).font_weight(gpui::FontWeight::BOLD).child(name.to_string()))
        .child(div().text_color(faint()).child("Not ported to GPUI yet"))
}
pub use my_mods::LibraryState;
pub use creator::CreatorUi;
