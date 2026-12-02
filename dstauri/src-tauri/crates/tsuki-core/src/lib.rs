//! Tsuki core: everything the desktop app and the TUI share.
//!
//! This crate deliberately has **no UI or Tauri dependency** so it can be
//! linked into `tsuki-cli` (and built on a machine without GTK/WebKit, e.g. a
//! phone running Termux). All I/O lives here: the JSON config, the SQLite
//! catalog, remote source clients and the yt-dlp download queue.
//!
//! The Tauri app re-exports these modules (`pub use tsuki_core::config;`), so
//! `crate::config::…` keeps working in `src-tauri/src/**`.

pub mod actions;
pub mod banners;
pub mod config;
pub mod db;
pub mod downloader;
pub mod error;
pub mod explore;
pub mod media_ids;
pub mod migrate;
pub mod network;
pub mod replacement;
pub mod runtime;
pub mod sources;
pub mod state;
pub mod updates;
pub mod youtube;
