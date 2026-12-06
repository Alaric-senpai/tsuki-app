//! Temporary-file hygiene for spawned downloader processes.
//!
//! The bundled `yt-dlp` is a PyInstaller one-file binary: every run unpacks
//! itself into a `_MEI*` directory under the process `TMPDIR` and normally
//! removes it on exit. Killed or crashed runs leak those directories, and on a
//! small `/tmp` tmpfs they eventually fill it until extraction fails with
//! "decompression resulted in return code -1".
//!
//! Two defences live here:
//!
//! * [`prepare`] gives every spawned process a private temp root under the app
//!   data directory instead of the shared system `/tmp`.
//! * [`spawn_cleaner`] prunes that root and stale intermediate download files
//!   (`.part`, `.ytdl`, `.temp.*`, fragment files) in the background, age-based
//!   so it can never touch an active download.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sqlx::SqlitePool;

use crate::db::queries;

/// Temp entries younger than this are left alone: a running process may still
/// own them.
pub const STALE_TEMP: Duration = Duration::from_secs(60 * 60);

/// Intermediates of a download that has not been touched for this long are
/// abandoned. A resumable `.part` file is kept until then.
pub const STALE_INTERMEDIATE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// How often the background cleaner runs.
const CLEAN_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Private temp root handed to every spawned yt-dlp/ffmpeg process.
pub fn temp_root(data_dir: &Path) -> PathBuf {
    data_dir.join("tmp").join("yt-dlp")
}

/// Create (if needed) and return the private temp root.
pub fn prepare(data_dir: &Path) -> std::io::Result<PathBuf> {
    let root = temp_root(data_dir);
    fs::create_dir_all(&root)?;
    Ok(root)
}

fn age(path: &Path) -> Option<Duration> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    SystemTime::now().duration_since(modified).ok()
}

/// Remove entries directly under `root` older than `max_age`.
///
/// Returns the number of removed entries. Files and directories are both
/// handled; a directory is removed recursively.
pub fn prune_dir(root: &Path, max_age: Duration) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(entry_age) = age(&path) else {
            continue;
        };
        if entry_age < max_age {
            continue;
        }
        let result = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        if result.is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Names yt-dlp uses for unfinished work. Deliberately explicit: a plain
/// extensionless file in a download folder is *not* treated as garbage.
fn is_work_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains(".part")
        || lower.contains(".ytdl")
        || lower.contains(".temp.")
        || lower.contains(".frag")
}

/// Remove abandoned intermediate files from one download folder.
///
/// Only names yt-dlp uses for in-progress work are considered and only when
/// untouched for `max_age`, so an active download is never deleted.
pub fn prune_intermediates(dir: &Path, max_age: Duration) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !is_work_file(name) {
            continue;
        }
        match age(&path) {
            Some(file_age) if file_age >= max_age => {}
            _ => continue,
        }
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// One full cleaning pass: the private temp root plus every series folder.
pub async fn clean_once(pool: &SqlitePool, data_dir: &Path) {
    prune_dir(&temp_root(data_dir), STALE_TEMP);
    let Ok(series) = queries::list_series(pool).await else {
        return;
    };
    for item in series {
        let dir = PathBuf::from(item.save_dir);
        prune_intermediates(&dir, STALE_INTERMEDIATE);
    }
}

/// Start the hourly cleaner on the shared runtime.
///
/// The first pass runs immediately, which also clears whatever a previous
/// crash left behind. Failures are silent: cleaning is best-effort and must
/// never disturb a download.
pub fn spawn_cleaner(pool: SqlitePool, data_dir: PathBuf) {
    // One cleaner per process, however many managers are built (tests build
    // several).
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    crate::runtime::spawn(async move {
        loop {
            clean_once(&pool, &data_dir).await;
            tokio::time::sleep(CLEAN_INTERVAL).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch_old(path: &Path) {
        fs::write(path, b"x").expect("write");
        let old = SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
        let times = std::fs::FileTimes::new().set_modified(old);
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open")
            .set_times(times)
            .expect("set mtime");
    }

    #[test]
    fn prune_intermediates_only_removes_stale_work_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let stale_part = dir.path().join("Episode 1.mp4.part");
        let stale_ytdl = dir.path().join("Episode 2.webm.ytdl");
        let fresh_part = dir.path().join("Episode 3.mp4.part");
        let finished = dir.path().join("Episode 4.mp4");
        touch_old(&stale_part);
        touch_old(&stale_ytdl);
        touch_old(&finished);
        fs::write(&fresh_part, b"x").expect("fresh part");

        let removed = prune_intermediates(dir.path(), STALE_INTERMEDIATE);

        assert_eq!(removed, 2);
        assert!(!stale_part.exists());
        assert!(!stale_ytdl.exists());
        assert!(fresh_part.exists(), "an active download is kept");
        assert!(finished.exists(), "a finished media file is never touched");
    }

    #[test]
    fn prune_dir_removes_old_entries_only() {
        let root = tempfile::tempdir().expect("temp dir");
        let old = root.path().join("_MEI0001");
        fs::create_dir_all(&old).expect("old dir");
        let fresh = root.path().join("_MEI0002");
        fs::create_dir_all(&fresh).expect("fresh dir");

        let old_mtime = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
        fs::File::open(&old)
            .expect("open dir")
            .set_times(std::fs::FileTimes::new().set_modified(old_mtime))
            .expect("set mtime");

        let removed = prune_dir(root.path(), STALE_TEMP);

        assert_eq!(removed, 1);
        assert!(!old.exists());
        assert!(fresh.exists(), "a live temp dir is kept");
    }

    #[test]
    fn temp_root_lives_under_app_data() {
        let root = temp_root(Path::new("/data/tsuki"));
        assert!(root.starts_with("/data/tsuki"));
        assert!(root.ends_with("yt-dlp"));
    }
}
