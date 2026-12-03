//! Patchtable – native user interface (egui/eframe). The file/world logic comes from pt-core, the sound from pt-audio.
#![allow(deprecated)] // egui 0.37: Id::new is marked deprecated but works unchanged
pub mod doc;
pub mod i18n;
pub mod beta; // beta marking (one switch for title, About, Welcome, Help)
pub mod missing; // missing sample/plugin files when loading a table (marker, window, replacement choice)
pub mod licenses; // licence of Patchtable (GPL-3.0-or-later) and of the third-party components, embedded; Help → Licences …
pub mod level;
pub mod scene_ext;
pub mod settings;
pub mod table;
pub mod adapters;
pub mod access;
pub mod editor_window;
pub mod glyphs;
pub mod theme;
pub mod jobs; // background jobs (update, export)
pub mod updates; // update check against the latest GitHub release
pub mod recovery;
pub mod actions;
pub mod variants;
pub mod state;
pub mod achievements;
pub mod achievements_defs;
pub mod lessons;
pub mod lessons_data;
pub mod shot;
pub mod icon;
pub mod idea;
pub mod bank_io;
pub mod wav_scene;
pub mod launch;
pub mod selfupdate; // self-update of the single exe (Windows/Linux)
pub mod assoc; // optional association with the operating system (portable file, no installation)
pub mod android; // Android tablets (platform-independent parts are testable; the rest sits behind cfg(target_os = "android"))
pub mod perf;
pub mod app;
pub mod menus;
pub mod titlebar;
pub mod play;
pub mod midi_hub;
pub mod noterec;
pub mod notes_out;
pub mod engine_link;
pub mod panels;
pub mod dialogs;
