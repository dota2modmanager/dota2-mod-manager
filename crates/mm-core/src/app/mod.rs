//! The app itself: settings, language, its window and tray, updates, logs, support and Discord.

pub mod app_info;
pub mod app_log;
pub mod cli;
pub mod crash_log;
pub mod diagnostics;
pub mod discord_auth;
pub mod discord_presence;
pub mod disk_space;
pub mod folder_size;
pub mod host_env;
pub mod i18n;
pub mod main_window;
pub mod media_plugins;
pub mod mod_doctor;
pub mod notice_text;
pub mod portable_update;
pub mod presence_status;
pub mod settings;
pub mod settings_view;
pub mod support_prompt;
pub mod telemetry;
pub mod tray;
pub mod ui_lang;
pub mod updater;
pub mod usage_stats;
pub mod write_jail;
