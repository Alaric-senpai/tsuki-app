//! Explore IPC commands: remote catalogs only.
//!
//! The logic lives in [`tsuki_core::explore`] so the TUI shares it exactly;
//! these handlers only unwrap Tauri state and register new media folders.

use tauri::State;

use crate::error::AppError;
use crate::sources::browse::{CatalogFilters, CatalogPage, SourceSeries};
use crate::sources::donghuastream::browse::{CatalogExtras, CatalogQuery};
use crate::state::AppState;

pub use crate::explore::{SourceImportResult, SourceInfo, source_infos};

/// Sources offered by the Explore dropdown.
#[tauri::command]
pub fn explore_sources(state: tauri::State<'_, crate::state::AppState>) -> Vec<SourceInfo> {
    let config = state.config().ok();
    let youtube_enabled = config
        .as_ref()
        .is_some_and(|value| value.youtube.enabled && !value.youtube.api_key.trim().is_empty());
    source_infos(youtube_enabled)
}

/// Genre chips and sort/status/type options for the active source.
#[tauri::command]
pub async fn explore_filters(
    state: State<'_, AppState>,
    source: String,
    refresh: Option<bool>,
) -> Result<CatalogFilters, AppError> {
    crate::explore::filters(&state, &source, refresh.unwrap_or(false)).await
}

/// Trending / genre / search results. `query.limit == 0` uses the configured
/// result limit.
#[tauri::command]
pub async fn explore_catalog(
    state: State<'_, AppState>,
    source: String,
    query: CatalogQuery,
    extras: Option<CatalogExtras>,
    refresh: Option<bool>,
) -> Result<CatalogPage, AppError> {
    if let Some(extras) = extras {
        crate::explore::catalog_with(&state, &source, query, extras, refresh.unwrap_or(false)).await
    } else {
        crate::explore::catalog(&state, &source, query, refresh.unwrap_or(false)).await
    }
}

/// Full details for one remote series, including its episode list.
#[tauri::command]
pub async fn explore_series(
    state: State<'_, AppState>,
    source: String,
    id: String,
    refresh: Option<bool>,
) -> Result<SourceSeries, AppError> {
    crate::explore::series(&state, &source, &id, refresh.unwrap_or(false)).await
}

/// Add a remote series to the library, optionally queueing the selected
/// episodes for download immediately.
///
/// An empty `episode_urls` list means "every episode".
///
/// `target_series_id` appends the selection to an existing library entry
/// instead of creating one. `series_name` names (and therefore names the
/// folder of) a new entry; empty falls back to the remote title.
#[tauri::command]
// Tauri commands naturally take AppHandle/State plus their IPC payload; this
// import action has eight arguments by design.
#[allow(clippy::too_many_arguments)]
pub async fn import_source_series(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    source: String,
    id: String,
    episode_urls: Vec<String>,
    download: bool,
    target_series_id: Option<i64>,
    series_name: Option<String>,
) -> Result<SourceImportResult, AppError> {
    let request = crate::explore::ImportRequest {
        source,
        id,
        episode_urls,
        download,
        target_series_id,
        series_name,
    };
    let register = |folder: &std::path::Path| {
        crate::allow_asset_dirs(&app, &[folder.to_path_buf()]);
    };
    crate::explore::import_series(&state, request, Some(&register)).await
}
