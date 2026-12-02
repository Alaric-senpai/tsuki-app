//! Thin Tauri adapters for the shared source update checker.

use tauri::State;

use crate::error::AppError;
use crate::state::AppState;
use crate::updates;

pub use crate::updates::SeriesUpdate;

/// Re-check every library entry that is marked for update checks.
#[tauri::command]
pub async fn check_series_updates(
    state: State<'_, AppState>,
) -> Result<Vec<SeriesUpdate>, AppError> {
    updates::check_series_updates(&state).await
}

/// Re-check one series from its own detail page, regardless of the global
/// update-check preference.
#[tauri::command]
pub async fn check_single_series_updates(
    state: State<'_, AppState>,
    series_id: i64,
) -> Result<SeriesUpdate, AppError> {
    updates::check_single_series_updates(&state, series_id).await
}

/// Opt a library entry in or out of update checks.
#[tauri::command]
pub async fn set_series_check_updates(
    state: State<'_, AppState>,
    id: i64,
    enabled: bool,
) -> Result<bool, AppError> {
    updates::set_series_check_updates(&state, id, enabled).await
}
