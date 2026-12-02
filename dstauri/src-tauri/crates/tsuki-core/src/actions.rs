//! Catalog actions shared by the desktop app and the TUI.
//!
//! These used to live inside `#[tauri::command]` handlers, which meant the TUI
//! would have had to copy the download-job construction and the "already
//! queued" rules. Keeping them here guarantees both front ends behave the same.

use crate::db::queries;
use crate::downloader::{self, DownloadSnapshot, Job};
use crate::error::AppError;
use crate::state::AppState;

/// True while a queue row still represents work in flight.
pub fn is_active_snapshot_state(state: &str) -> bool {
    matches!(
        state,
        "queued" | "paused" | "resolving" | "downloading" | "retrying"
    )
}

/// Queue one episode download using the current config.
///
/// Ordering matters: the episode row is marked `queued` *before* the queue
/// starts so the UI reflects intent immediately, even while another episode is
/// still downloading.
pub async fn enqueue_episode(
    state: &AppState,
    episode_id: i64,
) -> Result<DownloadSnapshot, AppError> {
    let pool = state.db().pool();
    let Some((episode, series)) = queries::episode_job_context(pool, episode_id).await? else {
        return Err(AppError::db("That episode no longer exists."));
    };

    if episode.status == "downloaded" {
        return Err(AppError::download(
            "That episode is already marked as downloaded. Sync the archive to re-check the disk.",
        ));
    }
    if episode.url.trim().is_empty() {
        return Err(AppError::download(
            "That episode has no page URL to download from.",
        ));
    }
    if state
        .downloads()
        .snapshot(episode_id)
        .is_some_and(|row| is_active_snapshot_state(&row.state))
    {
        return Err(AppError::download(
            "That episode is already in the download queue.",
        ));
    }

    let config = state.config()?;
    let settings = &config.settings;
    let quality = settings
        .get("default_quality")
        .map(String::as_str)
        .unwrap_or("720p");
    let container = settings
        .get("default_container")
        .map(String::as_str)
        .unwrap_or("mp4");
    let sub_langs = settings
        .get("sub_langs")
        .map(String::as_str)
        .unwrap_or("en");
    let max_retries = settings
        .get("max_retries")
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or(3)
        .max(1);
    let rate_limit_mb = settings
        .get("rate_limit_mb")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(0.0);
    let browser =
        downloader::normalize_browser(settings.get("browser_cookies").map(String::as_str));

    let save_dir = if series.save_dir.trim().is_empty() {
        let root = settings
            .get("global_save_dir")
            .map(String::as_str)
            .unwrap_or("~/Videos");
        queries::expand_dir(root).join(&series.name)
    } else {
        queries::expand_dir(&series.save_dir)
    };

    let job = Job {
        episode_id: episode.id,
        series_id: series.id,
        video_id: episode.video_id.clone(),
        page_url: episode.url.clone(),
        title: if episode.title.trim().is_empty() {
            format!("{} episode", series.name)
        } else {
            episode.title.clone()
        },
        save_dir,
        quality: quality.to_string(),
        container: container.to_string(),
        browser,
        // The legacy engine always asks for subtitles when the setting exists;
        // there is no separate toggle yet.
        write_subs: true,
        sub_langs: sub_langs.to_string(),
        rate_limit_mb,
        max_retries,
    };

    // Starting a download explicitly must actually start it: a queue left
    // paused from an earlier session otherwise accepts the row and never pumps.
    if state.downloads().is_paused() {
        state.downloads().pause_all(false);
    }

    queries::set_episode_status_by_id(pool, episode_id, "queued").await?;
    state.downloads().enqueue(job)
}

/// Requeue every episode still marked `queued` in the catalog.
///
/// The download queue lives in memory, so a restart would otherwise strand
/// rows the user asked for. Returns how many episodes were put back in line.
pub async fn resume_queued(state: &AppState) -> Result<usize, AppError> {
    let pool = state.db().pool();
    let ids = queries::queued_episode_ids(pool).await?;
    let mut resumed = 0usize;
    for id in ids {
        match enqueue_episode(state, id).await {
            Ok(_) => resumed += 1,
            Err(error) => log::warn!("could not resume episode {}: {}", id, error.message()),
        }
    }
    if resumed > 0 {
        log::info!("resumed {resumed} queued download(s) after startup");
    }
    Ok(resumed)
}
