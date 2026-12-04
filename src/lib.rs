#![allow(clippy::missing_errors_doc)] // `# Errors` sections add noise on an internal app API

pub mod app;
pub mod applet;
pub mod i18n;
pub mod catalog;
pub mod category;
pub mod config;
pub mod db;
pub mod fetch;
pub mod keybinds;
pub mod models;
pub mod normalize;
pub mod refresh;
pub mod status;
pub mod themes;

pub const APP_ID: &str = "com.github.heathm.MorningPaper";
pub const APPLET_ID: &str = "com.github.heathm.MorningPaperApplet";
