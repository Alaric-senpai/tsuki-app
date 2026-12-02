//! Lazy per-episode download-source resolution for series detail pages.
//!
//! A locally saved episode records where its playable media originates
//! (Dailymotion, YouTube, …). Resolution runs once per unresolved episode and
//! never mutates the stable page URL used for dedup.

use serde::Serialize;
use tauri::State;
use ts_rs::TS;
use url::Url;

use crate::db::queries;
use crate::error::AppError;
use crate::sources::{self, ResolvedMedia};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = "../../lib/ipc/bindings/")]
#[serde(rename_all = "camelCase")]
pub struct EpisodeSource {
    #[ts(as = "f64")]
    pub episode_id: i64,
    pub download_source: Option<String>,
    pub source_resolved: bool,
}

fn origin_from_media(media: &ResolvedMedia) -> String {
    let platform = media.platform.trim();
    if !platform.is_empty() {
        platform.to_string()
    } else if !media.source.is_empty() {
        media.source.clone()
    } else {
        origin_from_url(&media.url)
    }
}

fn origin_from_url(raw: &str) -> String {
    Url::parse(raw.trim())
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase))
        .map(|host| {
            host.trim_start_matches("www.")
                .split('.')
                .next()
                .unwrap_or(&host)
                .to_string()
        })
        .unwrap_or_default()
}

/// Resolve the source of every not-yet-downloaded episode once.
#[tauri::command]
pub async fn resolve_series_sources(
    state: State<'_, AppState>,
    series_id: i64,
) -> Result<usize, AppError> {
    let pool = state.db().pool();
    let pending = queries::unresolved_episodes(pool, series_id).await?;
    let mut resolved = 0usize;
    for (episode_id, url, _title) in pending {
        let origin = match sources::resolve_for_download(&url).await {
            Ok(Some(media)) => origin_from_media(&media),
            Ok(None) => origin_from_url(&url),
            Err(error) => {
                log::warn!(
                    "could not resolve source for episode {episode_id}: {}",
                    error.message()
                );
                "unavailable".to_string()
            }
        };
        queries::set_episode_download_source(pool, episode_id, &origin).await?;
        if !origin.is_empty() && origin != "unavailable" {
            queries::set_series_download_source(pool, series_id, &origin).await?;
        }
        resolved += 1;
    }
    Ok(resolved)
}

/// Read the stored source origins for one series detail page.
#[tauri::command]
pub async fn get_episode_sources(
    state: State<'_, AppState>,
    series_id: i64,
) -> Result<Vec<EpisodeSource>, AppError> {
    let rows = queries::episode_sources(state.db().pool(), series_id).await?;
    Ok(rows
        .into_iter()
        .map(
            |(episode_id, download_source, source_resolved)| EpisodeSource {
                episode_id,
                download_source,
                source_resolved: source_resolved != 0,
            },
        )
        .collect())
}

/// Stored series-level origin, if one has been resolved.
#[tauri::command]
pub async fn get_series_download_source(
    state: State<'_, AppState>,
    series_id: i64,
) -> Result<Option<String>, AppError> {
    queries::series_download_source(state.db().pool(), series_id).await
}
