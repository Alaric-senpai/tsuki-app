//! Filesystem locations.
//!
//! The TUI must see the **same** catalog, config and download folders as the
//! desktop app, so the directories are derived from the same bundle identifier
//! (`com.alaricsenpai.tsuki`) that `tauri.conf.json` uses.
//!
//! Overrides exist for development and for running two profiles side by side:
//! `--config-dir`, `--data-dir`, or `TSUKI_CONFIG_DIR` / `TSUKI_DATA_DIR`.

use std::path::PathBuf;

pub const APP_ID: &str = "com.alaricsenpai.tsuki";

/// Config and data roots for this process.
#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

fn home() -> Option<PathBuf> {
    env_path("HOME").or_else(|| env_path("USERPROFILE"))
}

/// Platform config root, following the same conventions Tauri uses.
fn config_root() -> PathBuf {
    if let Some(root) = env_path("XDG_CONFIG_HOME") {
        return root;
    }
    if cfg!(target_os = "macos")
        && let Some(home) = home()
    {
        return home.join("Library/Application Support");
    }
    if cfg!(target_os = "windows")
        && let Some(root) = env_path("APPDATA")
    {
        return root;
    }
    home().unwrap_or_else(|| PathBuf::from(".")).join(".config")
}

/// Platform data root, following the same conventions Tauri uses.
fn data_root() -> PathBuf {
    if let Some(root) = env_path("XDG_DATA_HOME") {
        return root;
    }
    if cfg!(target_os = "macos")
        && let Some(home) = home()
    {
        return home.join("Library/Application Support");
    }
    if cfg!(target_os = "windows")
        && let Some(root) = env_path("APPDATA")
    {
        return root;
    }
    home()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local/share")
}

impl Paths {
    /// Resolve from CLI flags, then environment, then platform defaults.
    pub fn detect(config_override: Option<PathBuf>, data_override: Option<PathBuf>) -> Self {
        let config_dir = config_override
            .or_else(|| env_path("TSUKI_CONFIG_DIR"))
            .unwrap_or_else(|| config_root().join(APP_ID));
        let data_dir = data_override
            .or_else(|| env_path("TSUKI_DATA_DIR"))
            .unwrap_or_else(|| data_root().join(APP_ID));
        Self {
            config_dir,
            data_dir,
        }
    }

    pub fn database(&self) -> PathBuf {
        self.data_dir.join("tsuki.db")
    }

    pub fn explore_cache(&self) -> PathBuf {
        self.data_dir.join("cache/explore")
    }

    /// Where an in-app yt-dlp/ffmpeg update is stored (mirrors the desktop app).
    pub fn bin_dir(&self) -> PathBuf {
        self.data_dir.join("bin")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_win_over_defaults() {
        let paths = Paths::detect(
            Some(PathBuf::from("/tmp/cfg")),
            Some(PathBuf::from("/tmp/data")),
        );
        assert_eq!(paths.config_dir, PathBuf::from("/tmp/cfg"));
        assert_eq!(paths.data_dir, PathBuf::from("/tmp/data"));
        assert_eq!(paths.database(), PathBuf::from("/tmp/data/tsuki.db"));
        assert_eq!(
            paths.explore_cache(),
            PathBuf::from("/tmp/data/cache/explore")
        );
        assert_eq!(paths.bin_dir(), PathBuf::from("/tmp/data/bin"));
    }
}
