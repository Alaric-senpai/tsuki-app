//! Download IPC commands.
//!
//! The frontend enqueues work here and listens to `download://state` /
//! `download://console` events. No process or network access crosses the IPC
//! boundary.

use tauri::State;

use crate::db::queries;
use crate::downloader::{self, DownloadSnapshot, clamp_concurrency};
use crate::error::AppError;
use crate::state::AppState;

pub use crate::actions::{enqueue_episode, resume_queued};

/// Queue one episode download.
#[tauri::command]
pub async fn enqueue_episode_download(
    state: State<'_, AppState>,
    episode_id: i64,
) -> Result<DownloadSnapshot, AppError> {
    enqueue_episode(&state, episode_id).await
}

/// Requeue any episodes still marked `queued` in the catalog (startup safety
/// net, also exposed so the UI can retrigger it).
#[tauri::command]
pub async fn resume_downloads(state: State<'_, AppState>) -> Result<usize, AppError> {
    resume_queued(&state).await
}

/// Change the number of simultaneous downloads and persist the preference.
#[tauri::command]
pub fn set_download_concurrency(
    state: State<'_, AppState>,
    limit: usize,
) -> Result<usize, AppError> {
    let limit = clamp_concurrency(limit);
    state.update_setting("concurrent_downloads", &limit.to_string())?;
    state.downloads().set_concurrency(limit);
    Ok(limit)
}

/// Ask the running download for one episode to stop.
#[tauri::command]
pub fn cancel_episode_download(
    state: State<'_, AppState>,
    episode_id: i64,
) -> Result<(), AppError> {
    state.downloads().cancel(episode_id);
    state.notify_library_changed();
    Ok(())
}

/// Sum the size of every series download folder.
#[tauri::command]
pub async fn scan_disk_usage(
    state: State<'_, AppState>,
) -> Result<downloader::disk::DiskUsage, AppError> {
    downloader::disk::scan_disk_usage(state.db().pool()).await
}

/// Disk usage of a single series folder, shown on its detail page.
#[tauri::command]
pub async fn scan_series_disk_usage(
    state: State<'_, AppState>,
    series_id: i64,
) -> Result<downloader::disk::SeriesUsage, AppError> {
    downloader::disk::scan_series_disk_usage(state.db().pool(), series_id).await
}

/// Download a newer yt-dlp into app data (preferred over the bundled copy).
#[tauri::command]
pub async fn update_ytdlp(state: State<'_, AppState>) -> Result<String, AppError> {
    if state.downloads().busy() {
        return Err(AppError::download(
            "Wait for the current downloads to finish before updating yt-dlp.",
        ));
    }
    let version = downloader::updater::update_ytdlp(state.data_dir()).await?;
    state.update_setting("ytdlp_version", &version)?;
    Ok(version)
}

/// Hold the whole queue: running jobs continue, no new ones start.
#[tauri::command]
pub fn pause_downloads(state: State<'_, AppState>, paused: bool) -> Result<(), AppError> {
    state.downloads().pause_all(paused);
    Ok(())
}

/// Whether new downloads are currently held.
#[tauri::command]
pub fn downloads_paused(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.downloads().is_paused())
}

/// Pause one episode, keeping its partial files. Works for queued and running jobs.
#[tauri::command]
pub fn pause_episode_download(state: State<'_, AppState>, episode_id: i64) -> Result<(), AppError> {
    state.downloads().pause_job(episode_id);
    state.notify_library_changed();
    Ok(())
}

/// Put a paused episode back at the head of the line.
#[tauri::command]
pub fn resume_episode_download(
    state: State<'_, AppState>,
    episode_id: i64,
) -> Result<(), AppError> {
    state.downloads().resume_job(episode_id);
    Ok(())
}

/// Move a waiting episode earlier (`-1`) or later (`1`) in the start order.
#[tauri::command]
pub fn move_download_in_queue(
    state: State<'_, AppState>,
    episode_id: i64,
    direction: i8,
) -> Result<(), AppError> {
    state.downloads().reorder(episode_id, direction);
    Ok(())
}

/// Every job the queue knows about in this session.
#[tauri::command]
pub fn download_queue(state: State<'_, AppState>) -> Result<Vec<DownloadSnapshot>, AppError> {
    Ok(state.downloads().snapshots())
}

/// Remove one job from the queue: stops it if it is still running and drops
/// its row. Returns whether the queue knew about it.
#[tauri::command]
pub fn remove_from_queue(state: State<'_, AppState>, episode_id: i64) -> Result<bool, AppError> {
    let known = state.downloads().remove(episode_id);
    state.notify_library_changed();
    Ok(known)
}

/// Drop finished jobs (`done`/`failed`/`cancelled`) from the queue. Running and
/// queued jobs are untouched. Returns the episode ids that were cleared.
#[tauri::command]
pub fn clear_download_queue(state: State<'_, AppState>) -> Result<Vec<i64>, AppError> {
    let cleared = state.downloads().clear_finished();
    if !cleared.is_empty() {
        state.notify_library_changed();
    }
    Ok(cleared)
}

/// Resolve a downloaded episode's file path from the catalog, so /watch keeps
/// working after a restart or after the live queue row is cleared.
#[tauri::command]
pub async fn downloaded_episode_path(
    state: State<'_, AppState>,
    episode_id: i64,
) -> Result<Option<String>, AppError> {
    queries::downloaded_episode_path(state.db().pool(), episode_id).await
}

/// One job's latest state, if the queue knows it.
#[tauri::command]
pub fn download_state(
    state: State<'_, AppState>,
    episode_id: i64,
) -> Result<Option<DownloadSnapshot>, AppError> {
    Ok(state.downloads().snapshot(episode_id))
}

/// Opt in to (or out of) background-download notifications. Downloads keep
/// running either way; this flag only controls completion notifications when
/// the window is not focused.
#[tauri::command]
pub fn set_background_downloads(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<crate::config::Config, AppError> {
    let config = state.update_setting("background_downloads", if enabled { "1" } else { "0" })?;
    state.downloads().set_background_notifications(enabled);
    Ok(config)
}

/// Drop every non-running queue row and reset matching catalog statuses.
#[tauri::command]
pub async fn unqueue_downloads(state: State<'_, AppState>) -> Result<Vec<i64>, AppError> {
    let removed = state.downloads().unqueue_all();
    if !removed.is_empty() {
        queries::reset_queued_episodes_to_not_started(state.db().pool(), &removed).await?;
        state.notify_library_changed();
    }
    Ok(removed)
}

/// Cancel every active download and drop all non-running rows.
#[tauri::command]
pub async fn cancel_all_downloads(state: State<'_, AppState>) -> Result<usize, AppError> {
    let running = state.downloads().cancel_all();
    let removed = state.downloads().unqueue_all();
    if !removed.is_empty() {
        queries::reset_queued_episodes_to_not_started(state.db().pool(), &removed).await?;
    }
    if !running.is_empty() || !removed.is_empty() {
        state.notify_library_changed();
    }
    Ok(running.len())
}

#[cfg(test)]
mod tests {
    use crate::actions::is_active_snapshot_state;

    use super::clamp_concurrency;

    #[test]
    fn enqueue_guard_recognises_every_active_state() {
        for state in ["queued", "paused", "resolving", "downloading", "retrying"] {
            assert!(is_active_snapshot_state(state), "{state}");
        }
        for state in ["done", "failed", "cancelled", "idle"] {
            assert!(!is_active_snapshot_state(state), "{state}");
        }
    }

    #[test]
    fn concurrency_accepts_custom_values_up_to_the_safe_limit() {
        assert_eq!(clamp_concurrency(0), 1);
        assert_eq!(clamp_concurrency(3), 3);
        assert_eq!(clamp_concurrency(12), 12);
        assert_eq!(clamp_concurrency(64), 64);
        assert_eq!(clamp_concurrency(1000), 64);
    }
}
